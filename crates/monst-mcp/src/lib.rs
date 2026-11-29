#![forbid(unsafe_code)]

//! The local spec MCP server; spec operations are shared with the CLI.

use std::collections::{BTreeMap, BTreeSet};

use monst_proto::spec::{NewSpec, SpecKind, SpecNode};
use monst_store::SpecProject;
use monst_trace::{GitRepository, Source, Target, TraceStore};
use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt,
    handler::server::{
        common::{schema_for_output, schema_for_type},
        tool::IntoCallToolResult,
        wrapper::Json,
    },
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
        JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
        Tool, ToolAnnotations,
    },
    service::RequestContext,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The MCP connection's failures to initialize or join.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not initialize Monst MCP: {0}")]
    Initialize(#[source] Box<rmcp::service::ServerInitializeError>),
    #[error("Monst MCP transport ended with an error: {0}")]
    Transport(#[from] tokio::task::JoinError),
}

#[derive(Clone)]
struct SpecTools {
    project: SpecProject,
    trace: TraceStore,
    repository: GitRepository,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SearchInput {
    /// A phrase to find in the project spec index.
    query: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct IdentityInput {
    /// A case-sensitive spec handle or stable ULID.
    identity: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum DraftKind {
    Epic,
    Tech,
    Task,
    Criterion,
}

impl From<DraftKind> for SpecKind {
    fn from(value: DraftKind) -> Self {
        match value {
            DraftKind::Epic => Self::Epic,
            DraftKind::Tech => Self::Tech,
            DraftKind::Task => Self::Task,
            DraftKind::Criterion => Self::Criterion,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CreateInput {
    kind: DraftKind,
    /// Unique hierarchical handle, for example E2.TS3.T4.
    handle: String,
    /// A single-line title without the handle.
    title: String,
    /// Optional immediate parent handle or ULID. Defaults to the parent encoded in the handle.
    parent: Option<String>,
    /// Markdown owned by the new spec.
    #[serde(default)]
    body: String,
}

#[derive(Serialize, JsonSchema)]
struct NodeInfo {
    id: String,
    handle: String,
    kind: String,
    status: String,
    title: String,
    /// The Markdown source path relative to the active repository.
    path: String,
    parent_id: Option<String>,
}

impl From<&SpecNode> for NodeInfo {
    fn from(node: &SpecNode) -> Self {
        Self {
            id: node.id.to_string(),
            handle: node.handle.to_string(),
            kind: node.kind.to_string(),
            status: node.status.to_string(),
            title: node.title.clone(),
            path: node.path.to_string_lossy().into_owned(),
            parent_id: node.parent_id.as_ref().map(ToString::to_string),
        }
    }
}

#[derive(Serialize, JsonSchema)]
struct SearchOutput {
    results: Vec<NodeInfo>,
}

#[derive(Serialize, JsonSchema)]
struct StatusOutput {
    node: NodeInfo,
    children: Vec<NodeInfo>,
}

#[derive(Serialize, JsonSchema)]
struct ContextOutput {
    task: NodeInfo,
    body: String,
    criteria: Vec<CriterionContext>,
    files: Vec<FileContext>,
    has_static_links: bool,
}

#[derive(Serialize, JsonSchema)]
struct CriterionContext {
    #[serde(flatten)]
    node: NodeInfo,
    body: String,
}

#[derive(Eq, Ord, PartialEq, PartialOrd, Serialize, JsonSchema)]
struct FileSource {
    source: ContextSource,
    revision: Option<String>,
}

#[derive(Eq, Ord, PartialEq, PartialOrd, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ContextSource {
    CommitTrailer,
    SymbolTag,
}

#[derive(Serialize, JsonSchema)]
struct FileContext {
    path: String,
    sources: Vec<FileSource>,
}

#[derive(Serialize, JsonSchema)]
struct CreateOutput {
    id: String,
    handle: String,
    path: String,
}

impl SpecTools {
    async fn search(&self, input: SearchInput) -> Result<Json<SearchOutput>, String> {
        let results = if input.query.trim().is_empty() {
            Vec::new()
        } else {
            self.project
                .search(&input.query)
                .await
                .map_err(|error| error.to_string())?
        };
        Ok(Json(SearchOutput {
            results: results.iter().map(NodeInfo::from).collect(),
        }))
    }

    async fn status(&self, input: IdentityInput) -> Result<Json<StatusOutput>, String> {
        let detail = self
            .project
            .show(&input.identity)
            .await
            .map_err(|error| error.to_string())?;
        Ok(Json(StatusOutput {
            node: NodeInfo::from(&detail.node),
            children: detail.children.iter().map(NodeInfo::from).collect(),
        }))
    }

    async fn context(&self, input: IdentityInput) -> Result<Json<ContextOutput>, String> {
        let detail = self
            .project
            .show(&input.identity)
            .await
            .map_err(|error| error.to_string())?;
        if detail.node.kind != SpecKind::Task {
            return Err(format!(
                "{} is a {}; spec.context requires a task handle or ULID",
                detail.node.handle, detail.node.kind
            ));
        }
        let identities = self
            .project
            .store()
            .list()
            .await
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|node| (node.handle, node.id))
            .collect::<BTreeMap<_, _>>();
        self.trace
            .reconcile(self.repository.clone(), move |handle| {
                handle
                    .parse::<monst_proto::spec::SpecHandle>()
                    .ok()
                    .and_then(|handle| identities.get(&handle).cloned())
            })
            .await
            .map_err(|error| error.to_string())?;
        let mut ids = Vec::with_capacity(detail.children.len() + 1);
        ids.push(&detail.node.id);
        ids.extend(detail.children.iter().map(|child| &child.id));
        let mut sources = BTreeMap::<_, BTreeSet<_>>::new();
        let mut has_static_links = false;
        for id in ids {
            let links = self
                .trace
                .links_for(id)
                .await
                .map_err(|error| error.to_string())?;
            has_static_links |= !links.is_empty();
            for link in links {
                let Target::File { path } = link.target else {
                    continue;
                };
                let source = match link.source {
                    Source::CommitTrailer => ContextSource::CommitTrailer,
                    Source::SymbolTag => ContextSource::SymbolTag,
                    _ => continue,
                };
                sources.entry(path).or_default().insert(FileSource {
                    source,
                    revision: link.revision,
                });
            }
        }
        let mut files = sources
            .into_iter()
            .map(|(path, sources)| FileContext {
                path: path.as_str().to_owned(),
                sources: sources.into_iter().collect(),
            })
            .collect::<Vec<_>>();
        files.sort_by(|left, right| {
            left.sources
                .first()
                .map(|file| &file.source)
                .cmp(&right.sources.first().map(|file| &file.source))
                .then(left.path.cmp(&right.path))
        });
        Ok(Json(ContextOutput {
            task: NodeInfo::from(&detail.node),
            body: detail.node.body,
            criteria: detail
                .children
                .into_iter()
                .map(|node| CriterionContext {
                    node: NodeInfo::from(&node),
                    body: node.body,
                })
                .collect(),
            has_static_links,
            files,
        }))
    }

    async fn create(&self, input: CreateInput) -> Result<Json<CreateOutput>, String> {
        let node = self
            .project
            .create(NewSpec {
                kind: input.kind.into(),
                handle: input
                    .handle
                    .parse()
                    .map_err(|error: monst_proto::spec::SpecValueError| error.to_string())?,
                title: input.title,
                parent: input.parent,
                body: input.body,
            })
            .await
            .map_err(|error| error.to_string())?;
        Ok(Json(CreateOutput {
            id: node.id.to_string(),
            handle: node.handle.to_string(),
            path: node.path.to_string_lossy().into_owned(),
        }))
    }
}

impl ServerHandler for SpecTools {
    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListToolsResult, ErrorData>> {
        std::future::ready(Ok(ListToolsResult::with_all_items(tools())))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        tools().into_iter().find(|tool| tool.name == name)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        match request.name.as_ref() {
            "spec.search" => call(request.arguments, |input| self.search(input)).await,
            "spec.status" => call(request.arguments, |input| self.status(input)).await,
            "spec.context" => call(request.arguments, |input| self.context(input)).await,
            "spec.create" => call(request.arguments, |input| self.create(input)).await,
            name => Err(ErrorData::invalid_params(
                format!("Unknown Monst tool {name:?}"),
                None,
            )),
        }
    }

    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("monst", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Use spec.context as the first repository action for each Monst task.",
            )
    }
}

fn tools() -> Vec<Tool> {
    vec![
        tool::<SearchInput, SearchOutput>(
            "spec.search",
            "Find spec identities in the active repository's full-text index.",
            true,
        ),
        tool::<IdentityInput, ContextOutput>(
            "spec.context",
            "Read a task, its acceptance criteria, and ranked static files. Call at task startup.",
            true,
        ),
        tool::<IdentityInput, StatusOutput>(
            "spec.status",
            "Read a spec's authored status and immediate child statuses by handle or ULID.",
            true,
        ),
        tool::<CreateInput, CreateOutput>(
            "spec.create",
            "Author a draft spec in the active project's canonical Markdown path.",
            false,
        ),
    ]
}

fn tool<I: JsonSchema + 'static, O: JsonSchema + 'static>(
    name: &'static str,
    description: &'static str,
    read_only: bool,
) -> Tool {
    Tool::new(name, description, schema_for_type::<I>())
        .with_raw_output_schema(schema_for_output::<O>())
        .with_annotations(
            ToolAnnotations::new()
                .read_only(read_only)
                .idempotent(read_only)
                .destructive(false)
                .open_world(false),
        )
}

async fn call<I, O, F>(
    arguments: Option<JsonObject>,
    operation: impl FnOnce(I) -> F,
) -> Result<CallToolResponse, ErrorData>
where
    I: serde::de::DeserializeOwned,
    O: Serialize + JsonSchema + 'static,
    F: Future<Output = Result<Json<O>, String>>,
{
    let input = serde_json::from_value(serde_json::Value::Object(arguments.unwrap_or_default()));
    match input {
        Ok(input) => operation(input).await.into_call_tool_result(),
        Err(error) => Ok(CallToolResult::error(vec![ContentBlock::text(format!(
            "Invalid tool arguments: {error}"
        ))])
        .into()),
    }
}

/// Serve MCP on this process's standard input and output until the client disconnects.
///
/// Cancellation drops the running service. An already-started spec creation may publish its
/// Markdown atomically. A later query refreshes the graph from the published source.
///
/// # Errors
///
/// Returns an error if the client cannot initialize or the transport task fails.
pub async fn serve_stdio(
    project: SpecProject,
    trace: TraceStore,
    repository: GitRepository,
) -> Result<(), Error> {
    let server = SpecTools {
        project,
        trace,
        repository,
    }
    .serve(rmcp::transport::stdio())
    .await
    .map_err(|error| Error::Initialize(Box::new(error)))?;
    server.waiting().await?;
    Ok(())
}
