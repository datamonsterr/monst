"""Check the domain boundary in Cargo's workspace metadata."""

import json
from pathlib import Path
import sys


metadata = json.load(sys.stdin)
workspace_ids = set(metadata["workspace_members"])
packages_by_id = {package["id"]: package for package in metadata["packages"]}
workspace = {packages_by_id[key]["name"]: packages_by_id[key] for key in workspace_ids}

domain = workspace["monst-domain"]
proto = workspace["monst-proto"]
proto_path = str(Path(proto["manifest_path"]).parent)
for dependency in domain["dependencies"]:
    if dependency["name"] != "monst-proto" or dependency.get("path") != proto_path:
        sys.exit(f"monst-domain can depend only on workspace monst-proto (found {dependency['name']})")

# Keep adapters and Tokio out of the domain even through protocol crate dependencies.
edges = {node["id"]: node["dependencies"] for node in metadata["resolve"]["nodes"]}
pending = list(edges[proto["id"]])
visited = {proto["id"]}
while pending:
    package_id = pending.pop()
    if package_id in visited:
        continue
    visited.add(package_id)
    name = packages_by_id[package_id]["name"]
    if package_id in workspace_ids or name == "tokio":
        sys.exit(f"monst-proto brings {name} into the domain dependency graph")
    pending.extend(edges[package_id])
