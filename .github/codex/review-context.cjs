function contextRepositoryId(context) {
  const id = context.payload?.repository?.id;
  if (Number.isSafeInteger(id) && id > 0 && String(id) === process.env.GITHUB_REPOSITORY_ID) {
    return id;
  }
}

function isSha(sha) {
  return typeof sha === 'string' && /^[0-9a-f]{40}$/i.test(sha);
}

function isRef(ref) {
  return typeof ref === 'string' && ref.trim().length > 0;
}

function validCoordinates(reviewed) {
  return Number.isSafeInteger(reviewed?.number) && reviewed.number > 0 &&
    Number.isSafeInteger(reviewed.repositoryId) && reviewed.repositoryId > 0 &&
    isSha(reviewed.headSha) && isRef(reviewed.headRef) &&
    isSha(reviewed.baseSha) && isRef(reviewed.baseRef);
}

function matchesBranch(branch, sha, ref, repositoryId) {
  return branch?.sha === sha && branch?.ref === ref && branch?.repo?.id === repositoryId;
}

async function verifiedPull(github, core, args, reviewed) {
  const { data: current } = await github.rest.pulls.get(args);
  if (current?.number === reviewed.number && current.state === 'open' &&
      matchesBranch(current.head, reviewed.headSha, reviewed.headRef, reviewed.repositoryId) &&
      matchesBranch(current.base, reviewed.baseSha, reviewed.baseRef, reviewed.repositoryId)) {
    return current;
  }
  core.notice('Review skipped because the pull request changed');
}

async function resolve({ github, context, core }) {
  const repositoryId = contextRepositoryId(context);
  const run = context.payload?.workflow_run;
  if (context.eventName !== 'workflow_run' || context.payload?.action !== 'completed' ||
      run?.status !== 'completed' || run.conclusion !== 'success' || run.event !== 'pull_request' ||
      run.path !== '.github/workflows/ci.yml' || repositoryId === undefined ||
      run.repository?.id !== repositoryId || run.head_repository?.id !== repositoryId) {
    core.notice('Review skipped because this is not a successful same-repository pull request CI run');
    return;
  }
  if (!Array.isArray(run.pull_requests) || run.pull_requests.length !== 1) {
    core.notice('Review skipped because the workflow run lacks a unique pull request association');
    return;
  }

  const [association] = run.pull_requests;
  const reviewed = {
    number: association?.number,
    headSha: association?.head?.sha,
    headRef: association?.head?.ref,
    baseSha: association?.base?.sha,
    baseRef: association?.base?.ref,
    repositoryId,
  };
  if (!validCoordinates(reviewed) ||
      !matchesBranch(association.head, run.head_sha, run.head_branch, repositoryId) ||
      association.base.repo?.id !== repositoryId) {
    core.notice('Review skipped because the pull request association disagrees with the workflow run or lacks an exact revision');
    return;
  }

  const args = { ...context.repo, pull_number: reviewed.number };
  if (await verifiedPull(github, core, args, reviewed)) return reviewed;
}

async function requiredChecksPass(github, repo, args, headSha) {
  const files = await github.paginate(github.rest.pulls.listFiles, args);
  const required = new Set();
  for (const { filename } of files) {
    if (/^(crates\/monst-ui\/|docs\/screenshots\/|tests\/e[25]\/)/.test(filename)) {
      required.add('browser');
    }
    if (filename.startsWith('apps/tauri/')) required.add('native-and-ui');
  }
  if (required.size === 0) return true;

  const checks = await github.paginate(github.rest.checks.listForRef, {
    ...repo, ref: headSha, filter: 'latest',
  });
  return [...required].every(name => checks.some(check =>
    check.name === name && check.conclusion === 'success' && check.app?.slug === 'github-actions'));
}

async function publish({ github, context, core, reviewed, result, allowApproval }) {
  if (!validCoordinates(reviewed) || reviewed.repositoryId !== contextRepositoryId(context)) {
    core.notice('Review skipped because the reviewed pull request is invalid or belongs to another repository');
    return;
  }
  if (typeof result?.summary !== 'string' || !['approve', 'comment'].includes(result.verdict) ||
      !Array.isArray(result.findings) || !result.findings.every(item =>
        typeof item?.criterion === 'string' && typeof item.location === 'string' &&
        typeof item.observation === 'string')) {
    core.setFailed('Codex returned an invalid review');
    return;
  }

  const findings = result.findings.map(item =>
    `- ${item.criterion} · ${item.location} — ${item.observation}`);
  const body = ['### Codex acceptance review', result.summary, ...findings]
    .join('\n\n').replaceAll('@', '@\u200b').slice(0, 24000);
  const args = { ...context.repo, pull_number: reviewed.number };
  const payload = { ...args, body, commit_id: reviewed.headSha };

  let current = await verifiedPull(github, core, args, reviewed);
  if (!current) return;
  let canApprove = allowApproval === true && current.draft === false &&
    result.verdict === 'approve' && result.findings.length === 0;
  if (canApprove) {
    canApprove = await requiredChecksPass(github, context.repo, args, reviewed.headSha);
    current = await verifiedPull(github, core, args, reviewed);
    if (!current) return;
    canApprove &&= current.draft === false;
  }

  try {
    await github.rest.pulls.createReview({ ...payload, event: canApprove ? 'APPROVE' : 'COMMENT' });
  } catch (error) {
    if (!canApprove || error.status !== 403) throw error;
    if (!await verifiedPull(github, core, args, reviewed)) return;
    core.notice('GitHub declined the approval, submitting a review comment');
    await github.rest.pulls.createReview({ ...payload, event: 'COMMENT' });
  }
}

module.exports = { resolve, publish };
