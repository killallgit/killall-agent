# Sandboxed agent execution: v1 design

Status: v1 product contract agreed, with skills CLI compatibility replacing the plugin-loader proposal.
This is a design record, not an implemented service or authorization to deploy it.
Research: [Agent Sandbox investigation](../research/agent-sandbox.md).

## Responsibility split

```text
Human or orchestrator
  -> Keycloak-authenticated launcher HTTP API
      -> approved definition + repository commit(s) + shared skills + durable run record
      -> bounded sandbox allocation
          -> portable killall-agent CLI
      -> durable results, credential revocation, allocation cleanup
```

The launcher is an in-cluster service. It owns authentication, authorization,
allocation, deadlines, concurrency, records, and cleanup. The runner remains a
Kubernetes-independent model/tool loop that can also run locally. No custom
operator or MCP interface is required for v1.

## Accepted product contract

### Workers and workspaces — Q1–Q3

- Agents collaborate on the same project repositories. A run may involve one or
  more authorized repositories; each run has its own writable checkout and task
  branch in each assigned repository. Do not create a separate repository per run.
- Skills are downloaded to a shared persistent volume and mounted read-only in
  worker pods. Workers do not modify the shared skills.
- The coding role may edit files, execute commands/tests, and push its assigned
  task branch. It may not merge protected branches.
- A trusted launcher allocates from approved templates. Workers receive no
  Kubernetes credentials and cannot allocate more sandboxes.
- Full coding tools are new work: today's runner provides read/list/search only.

### Identity and authority — Q4, Q8

- Keycloak authenticates humans/orchestrators and supplies coarse API permissions.
- The launcher validates tokens and enforces repository/template authorization
  and run ownership. Keycloak does not replace Forgejo or Kubernetes permissions.
- Running an approved definition and publishing/changing definitions require
  separate permissions. Callers cannot override images, tools, credentials, or
  security settings outside the approved definition.
- Ephemeral workers do not each get a Keycloak client. They receive only needed
  task credentials, not the caller's broad credentials.
- Fine-grained Keycloak Authorization Services are deferred.

### Inputs and shared skills — revised v1 scope

- Resolve project repository refs to exact commits before starting and record
  the agent definition used by each run.
- A trusted setup/download step places skills on a shared persistent volume.
  Agents consume local paths such as
  `file:///shared/.agents/skills/caveman`;
  they do not each fetch skills at startup.
- Mount the skills volume read-only in workers. Give write access only to the
  trusted setup/update process, not to agent runs.
- Use storage that can be shared across the eligible sandbox nodes; existing
  application/backup shares are not automatically approved for this purpose.
- V1 has no skill-version catalog, OCI packaging, digest pinning, or historical
  bundle-retention machinery. Exact skill-content replay is not guaranteed.
- Versioned skill distribution via OCI, immutable digests, and retaining current
  plus two previous versions (with active-reference exceptions) are v2 work.

#### Skills CLI compatibility — v1

Use the skill-directory format installed by Vercel's
[`npx skills`](https://github.com/vercel-labs/skills). A trusted installer
populates `.agents/skills/<name>/` on the shared volume, preserving `SKILL.md`
and companion scripts, references, and assets. Workers mount the installed
content read-only and load selected skills through existing local-path support.
Any installer-generated links must resolve within content mounted in workers.

Do not add a `plugin.json` requirement, collection-to-plugin conversion, or
plugin-manifest loader for this slice. Hooks and other plugin behavior are
separate work. This skills-directory compatibility does not claim full Agent
Plugins conformance and does not require Claude or Codex to run.

#### Initial skill sources

- [killallgit/killall-skills](https://github.com/killallgit/killall-skills)
- [JuliusBrussee/caveman](https://github.com/JuliusBrussee/caveman), starting with
  the `skills/caveman` skill; source confirmed from the local install's lockfile.
- [mattpocock/skills](https://github.com/mattpocock/skills)

Use the installer's skill-name layout rather than inventing source-collection
namespaces. If sources provide the same skill name, explicitly choose which
source supplies that installed skill; do not silently overwrite it. Approved
agent definitions select the skills they need, rather than injecting every
installed skill into every agent's prompt.

### Results and acceptance — Q6, Q10

- Persist the final answer, execution status, branch/commit references, logs,
  and test evidence outside the sandbox before release.
- A successful process exit is not proof that task requirements were met.
- The requesting human/orchestrator decides acceptance. No automatic LLM judge
  is introduced in v1.
- Results and logs are private run data, accessible only through authorized
  ownership/permission checks. Do not deliberately persist credential payloads.

### Capacity, deadlines, retries, cancellation — Q7, Q9, Q11–Q12

- Approved templates set maximum runtime; callers can shorten but not extend it.
- Enforce deadlines outside the agent and collect available evidence on failure.
- Release allocations after evidence capture, including failed/timed-out runs.
  Interactive debugging and indefinitely retained failed sandboxes are deferred.
- Enforce configurable concurrency limits. Reject excess submissions with a
  clear retryable response; no durable submission queue in v1.
- A repeated submission with the same idempotency key returns the original run;
  reuse with a different request must not silently mutate that run.
- Do not automatically rerun interrupted or failed agent execution. A deliberate
  new attempt receives a new run ID.
- Cancellation stops further work and cleans up; it does not undo completed
  pushes or other external effects. Record uncertain outcomes honestly.
- Cleanup/revocation must recover after launcher interruption; process shutdown
  handlers alone are not the durable lifecycle mechanism.

### Interface and retention — Q13–Q15

- Small HTTP API: submit, inspect, retrieve results, cancel.
- MCP is deferred until a consumer needs it; a future adapter wraps these same
  operations instead of defining a second control plane.
- Administrator-configurable default retention is 30 days for run records,
  answers, logs, and artifacts. Forgejo retains commits under its own policy.
- Submission idempotency is guaranteed while its run record is retained.

## Infrastructure facts checked on 2026-12-05

Read-only Laurel inspection used its explicit Devbox configuration and context
preflight. No workloads, tokens, databases, or storage were created or changed.

| Area | Evidence and consequence |
| --- | --- |
| OCI mounts — v2 only | Live nodes report Kubernetes v1.36.6, Talos v1.13.12, containerd 2.2.10. Kubernetes 1.36 makes ImageVolume GA/default-on; containerd added basic support in 2.1 and subpaths in 2.2. A gVisor image-volume trial is still unperformed and is not a v1 prerequisite. |
| OCI bundle format — v2 only | Kubernetes delegates format support to the runtime. An ordinary OCI filesystem image is the candidate, not an arbitrary ORAS blob. Caching is per node; read-only does not imply noexec. |
| Forgejo | Live image is Forgejo 17.0.2. Tagged source supports repository-selected PATs alongside operation scopes. Existing platform configuration is HTTPS-only, so SSH deploy keys would require a platform change, not merely selecting another credential. |
| Credential limits | PAT repository selection is not a task-branch restriction. Neither inspected PAT schema nor token model provides native expiry; revoke credentials explicitly and reconcile unfinished cleanup. |
| Branch protection | Protecting pushes and authorizing merges are distinct. The launcher must not assume a scoped write token forbids API merges; the worker identity must be excluded by the target repository's enforcement policy. |
| Run records | Existing shared PostgreSQL HA reports 3 instances ready and healthy. A dedicated launcher database/role has not been provisioned or authorized. |
| Artifact storage | Existing NFS-backed RWX claims are in use, alongside node-local storage classes. Those existing application/backup exports are not an approved general artifact directory. No suitable object-store endpoint was established. |

Proposed storage, not yet selected/deployed: reuse shared PostgreSQL for run
records and choose a dedicated durable artifact location rather than adding a
new database or assuming ephemeral sandbox PVCs are durable outputs.

## Shared repositories and write enforcement — Q16

The user rejected separate run repositories: many agents work on the same
project repository or set of repositories. Isolation is per-run workspace,
not a duplicated Forgejo repository. Record the commit/branch for every assigned
repository; cross-repository pushes are not an atomic transaction.

Repository-selected Forgejo credentials restrict writes to the approved
repository set, but not to one task branch. A worker with repository write
access could affect other unprotected branches/tags there.

Accepted for v1: give workers repository-scoped write credentials with
server-enforced protected-ref restrictions. Task-branch ownership is a
coordination rule, not a credential boundary: a worker could modify another
agent's unprotected branch or tag in an assigned repository. Strict branch-level
publication through a trusted publisher is deferred. Do not claim branch-level
isolation from a repository-scoped token.

## Validation still required before implementation/deployment

The [shared skills volume proof](shared-skills-volume.md) and GitOps mount
rollout passed. Cross-node reads, worker write denial, persistence, and trusted
installation access were verified; existing claimed agents were preserved.
Remaining checks for the full worker platform:
- Forgejo authorization tests in disposable repositories: selected versus other
  repository access; protected push/merge denial; credential revocation.
- Verify the accepted repository-scoped worker write model and protected-ref
  enforcement; do not claim isolation between unprotected task branches.
- Select and authorize the dedicated result-storage location and database role.
- Prototype one-shot dispatch through the approved template/claim path; a warm
  pool needs a waiting process, not an agent that executes before receiving work.
- Design persisted run transitions and crash reconciliation before promising
  idempotency, deadlines, cleanup, or credential revocation across failures.

## Primary-source references

- Kubernetes 1.36 feature gate: https://github.com/kubernetes/kubernetes/blob/v1.36.0/pkg/features/kube_features.go#L1518-L1523
- Image-volume type/format contract: https://github.com/kubernetes/kubernetes/blob/v1.36.0/staging/src/k8s.io/api/core/v1/types.go#L205-L218
- Image volumes: https://kubernetes.io/docs/reference/storage/volume-types/#image
- containerd image mounts: https://github.com/containerd/containerd/releases/tag/v2.1.0
- containerd subpaths: https://github.com/containerd/containerd/releases/tag/v2.2.0
- Forgejo token restrictions: https://forgejo.org/docs/v17.0/user/authentication/token-scope/
- Forgejo token creation fields: https://codeberg.org/forgejo/forgejo/src/tag/v17.0.2/modules/structs/user_app.go#L28-L37
- Forgejo repository reducer: https://codeberg.org/forgejo/forgejo/src/tag/v17.0.2/services/authz/specific_repos_reducer.go#L17-L48
- Forgejo token model: https://codeberg.org/forgejo/forgejo/src/tag/v17.0.2/models/auth/access_token.go#L62-L78
- Forgejo merge allowlist: https://codeberg.org/forgejo/forgejo/src/tag/v17.0.2/models/git/protected_branch.go#L153-L173
- Keycloak authorization model: https://www.keycloak.org/docs/latest/authorization_services/index.html

Local primary evidence: read-only node/storage/PVC/CloudNativePG/Deployment
queries; `laurel-k8s/docs/{postgres-redis,storage,forgejo}.md`; existing
infrastructure manifests. Private endpoints and credential values are omitted.
