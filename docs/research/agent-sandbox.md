# Agent Sandbox: pairing YAML-defined Rust agents with Laurel sandboxes

## Scope and source pin

**Subsequent scope decision:** v1 uses skills downloaded to a shared persistent
volume, mounted read-only in workers. Skill versioning and OCI distribution are
v2, not prerequisites for the first implementation. See the
[accepted design](../design/sandbox-execution.md).

Researched **2026-12-05 UTC**, using official repositories, documentation, and source only.
The latest GitHub release observed was **v1.0.13**, published 2026-12-03;
this note describes its commit **`6e91e34a435c820b91ca3130741d66e4a1c288ce`**, not moving `main`.[release]
Upstream links are commit-pinned except release and separately maintained runtime/Kubernetes docs.
Laurel is running **v1.0.11**, so latest-source capability must not be mistaken for deployed capability.

**No cluster changes.** Research included read-only Laurel inspection after its context preflight,
plus the existing infrastructure and agent-sandboxes source. No sandbox was created, no workload
command was executed, no credential values were printed, and no MCP endpoint was exposed.

## Bottom line

Agent Sandbox is a **Kubernetes workload orchestrator**, not itself a code-execution service
or a kernel-isolation implementation. Its controller creates and manages sandbox Pods;
gVisor/Kata isolation requires a separately installed runtime selected through `runtimeClassName`.[overview][threat]

For this project's current runner, **putting the whole one-shot agent inside a Sandbox is the
smallest initial integration** (recommendation). Keeping the agent outside and moving tools into
sandboxes is also possible, but requires new remote-tool plumbing and an execution/file server.
**An installed controller does not prove a rich runtime API, router, SDK service, or MCP endpoint exists.**[assembly][daemon][mcp]

## Laurel: what is already there

Read-only observations on 2026-12-05 used `laurel-k8s`'s Devbox environment, its explicit
kubeconfig/Talos configuration, and verified context `admin@laurel-k8s`—not the shell's default
work-cluster context. Evidence commands, run only after `task preflight`:

```sh
devbox run -- kubectl -n agent-sandbox-system get deployment
devbox run -- kubectl -n sandboxes get sandboxtemplates,sandboxwarmpools,services
devbox run -- kubectl get runtimeclass gvisor
devbox run -- kubectl -n sandboxes get networkpolicies
devbox run -- kubectl -n sandboxes get role sandbox-operator
```

| Observation | Meaning for this project |
| --- | --- |
| One ready controller, image `agent-sandbox-controller:v1.0.11` | Control plane and extensions are already installed; a new controller is unnecessary. |
| `opencode` template; `opencode-pool` has 1 ready / 1 desired | Whole-agent-in-sandbox is already the cluster's working pattern, although killall-agent has not been run there. |
| Template selects `gvisor`; RuntimeClass handler is `runsc` with node selection | Isolation is explicitly configured, not provided by the CRD itself. This is configuration evidence, not an escape-resistance test. |
| Template uses `Unmanaged` network-policy management, disables service-account automount, and requires non-root | Preserve these existing platform boundaries in any new template. |
| Default-deny, DNS, model-service, memory-service, and opt-in internet policy names are present | Manifests define selective egress; GitHub fetching needs the internet opt-in or prepackaged skills. No connectivity/enforcement test was run. |
| No sandbox Services; only controller Service on port 8080 in its namespace | The controller port is not evidence of a sandbox execution API. No upstream router/MCP workload was identified in the inspected manifests or name/image inventory. This does not exclude a custom or externally hosted endpoint. |
| `sandbox-operator` can create/delete claims, read templates/pools/sandboxes, and read logs/exec | Reuse the narrow caller identity. It cannot create direct Sandboxes/templates; those remain platform-admin actions. |

Existing local primary sources: `laurel-k8s/docs/agent-sandbox.md`,
`laurel-k8s/apps/sandboxes/{network-policies,operator-rbac}.yaml`, and
`agent-sandboxes/{AGENTS.md,sandbox_agent.py,deploy/opencode.yaml}`. The prototype launcher
already tracks runs, claims from `opencode-pool`, starts a process through Herdr, and explicitly
releases claims; it is hard-coded to that pool/container, not a generic killall-agent launcher.
Earlier research also exists under `agent-sandboxes/research_notes/Practical agent sandbox orchestration/`.

**Source/deployment mismatch:** live OpenCode image is v0.5.0, while the inspected local manifest
pins v0.4.2. Reconcile the intended deployment source before reusing/applying that manifest.
Private image locations and credential configuration are intentionally not reproduced here.

## Local runner: what actually needs pairing

The local [README][local-readme] and [entry point][local-main] describe a YAML-defined Rust/Rig CLI:
load instructions, provider configuration, and local tools; submit one prompt (up to ten model/tool
turns); print the answer; exit. It is a **one-shot read-only tool process**, not a persistent server.
Its `read`, `list`, and `search` workspace is the launch directory.

GitHub skills are fetched inline as a temporary shallow clone of the public default branch. The prompt
lists their names and descriptions, and the model reads their files with a `skill` tool. No scripts
execute or software installs.
Fetching needs Git/network access; ref selection and private-repository authentication are unsupported.
Provider configuration comes from `~/.pi/agent/models.json`, including literal or command-resolved
credentials. There is **no MCP client**; the local tool-server handle is not remote MCP support.
These are local runner facts, not upstream capabilities.[local-readme][local-main]

## Control plane: resources and lifecycle

All four resources are namespaced. Core uses `agents.x-k8s.io/v1beta1`; extensions use
`extensions.agents.x-k8s.io/v1beta1`.[api]

| Resource | Current official behavior at the pin |
| --- | --- |
| `Sandbox` | Owns a singleton Pod and optional headless Service/PVCs. `podTemplate` supplies the workload, not agent YAML. New Services require `spec.service: true`; omission does not create one. |
| `SandboxTemplate` | Reusable Pod/storage blueprint plus network and claim-injection policies. Editing a template does not update already-claimed workloads. |
| `SandboxWarmPool` | References a template and maintains unclaimed Sandboxes (`replicas` defaults to 1; 0 is valid). `OnReplenish` is the default update strategy; `Recreate` replaces stale unclaimed members only. |
| `SandboxClaim` | References a **warm pool**, not a template directly. Takes ownership of a pool Sandbox or cold-creates from its template when no suitable warm member is available. Claim status identifies the bound Sandbox. |

Sources: [API][api], [claim controller][claim]. Claim-specific env/PVC templates force cold creation
and require template permission; both injection policies default to `Disallowed`.
Warm allocation does not guarantee zero startup time or infinite capacity.[api]

`operatingMode: Suspended` deletes the Pod but retains the Sandbox and its volumes; `Running`
creates a new Pod. **This is not process/memory checkpointing:** PVC data survives, but processes,
RAM, and `emptyDir` do not. Running intent is distinct from observed `Ready`.[api][python]

A Sandbox's absolute `shutdownTime` tears down Pod/Service; default `shutdownPolicy: Retain`
keeps the CR and its PVCs, while `Delete` removes the CR. Without a shutdown time it does not
expire automatically. Claim lifecycle differs: claim expiry **always deletes its Sandbox**;
claim `Retain` retains only the claim record. Claims also support `ttlSecondsAfterFinished`.
`Finished` follows terminal **Pod** phase, not completion of an individual remote command.[api][controller]

PVC templates are immutable on a Sandbox; owned PVCs are garbage-collected when its CR is
deleted. Actual underlying-volume retention/deletion follows the storage reclaim policy;
CR deletion is not proof of secure data erasure. Do not delete CRDs to clean up one run:
upstream warns that CRD removal deletes those custom resources cluster-wide.[api][storage][overview]

## Data plane: execution runtime, router, SDK, MCP

Do not confuse the **isolation runtime** (gVisor/Kata) with the **workload API daemon** (`sandboxd`).
The latter runs inside the workload container and supplies gRPC process execution on **9090**
and REST filesystem/health/metadata APIs on **8080**. Processes execute in the daemon's container;
a shared `/workspace` volume shares files, not another container's installed binaries.
Its file-path/cwd confinement is not a chroot or a promise that arbitrary commands can access
only workspace files: source launches ordinary child processes in that container.[daemon][process]

Official SDK source includes Go, Python, and TypeScript, but no first-party Rust SDK.
Go/Python manage claim readiness/lifecycle and runtime calls. Legacy `python-runtime` and `sandboxd`
have distinct protocols/capabilities; select compatible versions rather than assuming every image
supports commands, streaming, or file APIs.[clients][python][go][daemon]

The optional **Sandbox Router** proxies HTTP/gRPC to sandbox listeners using `X-Sandbox-*`
routing metadata. It does not provision Sandboxes. Connectivity choices include an external
Gateway → router, a Kubernetes-authorized tunnel → router, or trusted in-cluster direct
Pod-IP/Service access. A public Gateway is not necessary. Python tunnels invoke `kubectl`;
Go can use native port-forwarding. Upstream documents direct workload port-forward limitations
for gVisor/Kata and provides router-tunnel modes instead.[router][python][go]

Service DNS requires a Service; pool Sandboxes need not have one. Router cache or explicit
Pod-IP routing can avoid DNS, but cache mode needs Pod read/watch permissions, and scoped-token
v2 rejects explicit Pod-IP overrides. Pick one coherent connectivity/authentication combination.[router][api]

A **separate Python MCP integration** needs its own process/configuration, Kubernetes credentials,
compatible runtime, and network path. It is not in the controller assembly; this Rust runner needs
a new MCP client/adapter to consume it.[mcp][assembly]

At v1.0.13 it registers exactly nine tools: `create_sandbox`, `delete_sandbox`, `execute_command`,
`upload_file`, `download_file`, `list_files`, `file_exists`, `get_sandbox_status`, and
`get_sandbox_health`. `sandboxes://{namespace}` is a resource template, not a tenth tool.
The shipped transport is stateful Streamable HTTP at `/mcp`, port 8000.[mcp-source][mcp-app]

**Version distinction:** the v1.0.11 source registers eight tools, without `get_sandbox_health`;
SDK, sandboxd, router, and controller sources changed between the inspected releases.
They are separate components: running a v1.0.11 controller does not establish which MCP/SDK
version is available or prove cross-version compatibility.[mcp-old][comparison]

For a future MCP deployment (not performed here):

1. Create a dedicated template/image running `sandboxd`, plus a claimable warm pool. Installing
   just the controller or using an OpenCode image does not supply the daemon's API.
2. Run the MCP server with a namespace-scoped ServiceAccount and
   `K8S_SANDBOX_CONNECTION__TYPE=sandboxd-in-cluster`. Choose explicit Pod-IP or Service mode;
   Service mode requires `spec.service: true`. This route does not need a public Gateway/router.
3. Permit only the MCP workload to reach sandboxd REST 8080 and gRPC 9090; retain Laurel's
   `Unmanaged` policy ownership and restricted egress. Add runtime authentication/transport protection.
4. Protect the MCP endpoint with authentication. Upstream configures **no inbound authentication**;
   session labels are ownership bookkeeping, not user identity or an authorization boundary.
5. Set explicit expiry and deletion behavior. MCP uses SDK `cleanup=False`; disconnect does not
   delete its sandboxes. Creation defaults to a 300-second expiry, configurable by the caller.[mcp][mcp-source][mcp-create]

## Two viable pairings (recommendations, not implemented here)

**A. Whole agent in the Sandbox — start here.** Build a Linux image containing the Rust binary,
its runtime dependencies/CA roots, and Git if fetching skills at startup. Supply the YAML and
instruction files and a bounded workspace; launch from that workspace. Supply only the selected
provider configuration/credential, not the host's whole home directory or kubeconfig.
No execution daemon, router, SDK, or MCP is needed just to launch this container.[local-readme][api]
Keep allocation/cleanup outside the worker; do not give the worker a kubeconfig or let it choose
arbitrary Pod specs. Existing shared sandbox credentials should not automatically be copied into
a new reader-agent image: give it only its selected provider credential.

Use `restartPolicy: Never` for a one-shot and collect stdout/stderr and exit status before
cleanup. Prefer a direct Sandbox initially: the agent can finish too quickly to make a useful
Ready warm-pool member. Creating a direct Sandbox requires a trusted platform identity, since
Laurel's existing caller role is claim-only. If reusing warm allocation instead, add a dedicated
template with a long-lived waiting worker/runtime and dispatch after binding. Generalizing the
existing launcher is smaller than inventing another operator, but still **new work**; neither its
hard-coded OpenCode path nor this Rust CLI implements generic dispatch. Persist outputs before
release.[controller][api]

**B. External agent, remote tools.** Keep the model loop/provider secret outside; provision a
sandbox runtime, stage the intended workspace, and replace local tool implementations with
bounded remote read/list/search operations. `sandboxd` or the MCP integration can be a transport
foundation, but neither automatically preserves this project's read-only contract: their full
APIs include writes and arbitrary execution. Do not expose shell execution merely to emulate
read-only search without explicitly accepting that larger authority.[daemon][mcp][local-readme]

This keeps provider credentials outside but adds transport authorization, workspace synchronization,
output limits, cancellation, and allocation ownership—not supplied by the controller.[router][daemon]

## Minimum dependencies and permissions to establish later

- **Platform installation:** Kubernetes ≥1.25 with CRD CEL validation enabled; upstream recommends
  ≥1.29. Intermediate versions are not regularly tested. Gateway API/controller versions have
  additional requirements (the full Gateway API v1.5 bundle needs ≥1.31).[overview]
- **Installer privileges:** permission to install CRDs, namespace, controller Deployment/service
  account, ClusterRoles/bindings. Use a pinned release asset rather than raw `ko://` source image
  placeholders. Core-only suffices for direct Sandboxes; template/claim/pool workflows need the
  extensions CRDs **and enabled extension controllers**.[overview][assembly][deployment]
- **Controller authority:** core RBAC manages Pods, Services, PVCs, Sandboxes, events, and leader
  leases; extensions additionally manage claims/templates/pools and NetworkPolicies. These are
  trusted controllers, not permissions to give to each agent.[core-rbac][extension-rbac]
- **Caller authority:** namespace-scoped Sandbox create/get/watch/delete for direct orchestration;
  claim-based clients need claim lifecycle permissions and Sandbox reads. SDK/MCP exact verbs
  depend on operations; MCP documents claim create/get/list/watch/delete and Sandbox
  get/list/watch. Add log reads, port-forward, or Gateway reads only for the chosen path.
  Restrict template/pool/direct Pod-spec authoring to trusted operators.[threat][mcp][python]
- **Workload prerequisites:** schedulable capacity, pullable matching-architecture image, needed
  workspace inputs, and a StorageClass/provisioner only if using PVCs. Secure runtime classes
  require installed/configured node handlers; a RuntimeClass object alone is insufficient.
  For remote tools, add the runtime image and compatible connectivity/authentication.[api][gvisor-setup][kata-setup]

## Security guarantees and important non-guarantees

- **Isolation is delegated.** gVisor interposes an application kernel; Kata uses lightweight VMs
  with hardware virtualization. Neither the CRD nor a runtime name proves either is active or
  eliminates escape risk. Verify handler/node compatibility and actual selected runtime later;
  enforce nonprivileged Pod specs, resource limits, and restricted mounts through platform policy.[threat][gvisor][kata]
- **Credentials are not hidden from workload code.** A whole-agent deployment needs provider
  access; minimize its scope/lifetime. Template provisioning defaults service-account token
  automount to false when unspecified; bare Sandboxes do not receive that extension default.
  Command children inherit daemon environment. Do not inject orchestration/cloud credentials.[api][daemon][process]
- **Egress is not deny-all by default.** Managed template policy allows public IPv4/IPv6 while
  excluding specified private/link-local ranges; ingress allows router-labelled Pods in
  `agent-sandbox-system`. Source explicitly blocks internal cluster DNS by default. That can
  break provider/GitHub name resolution. Custom policy replaces defaults; bare Sandboxes do not
  automatically get template policy. Plan explicit DNS, model-provider, and GitHub access.[network]
- **NetworkPolicy needs an enforcing CNI** and policies are additive. Public-internet access is
  not an exfiltration barrier or hostname allowlist; other matching policies may broaden access.
  Laurel's policy intent was read and policy inventory verified; effective traffic enforcement,
  service mesh/encryption, and model connectivity were not tested.[netpol]
- **Data-plane auth is separate from Kubernetes RBAC.** Router defaults to `allow-all`;
  TokenReview authenticates a principal but does not authorize a particular Sandbox (and requires
  explicit token enforcement). Scoped-token v2 can bind target UID/operations. `sandboxd` defaults
  to no client auth and no TLS; optional bearer authentication is not encryption. Restrict direct
  access so callers cannot bypass router authorization.[router][daemon]

## Failure and cleanup checklist for a future trial

Treat these as acceptance conditions, not observed Laurel failures:

- Distinguish API validation/RBAC failures, disabled controllers, missing pool/template, image pull,
  runtime-handler errors, unschedulable resources, PVC provisioning, and readiness timeouts.
  Pool exhaustion can cold-start; env/PVC overrides cannot consume warm Pods.[api][claim][python]
- Pod Ready does not prove the runtime API/protocol/auth works. Missing Service/cache, wrong
  namespace/port, DNS/NetworkPolicy denial, or a non-listening process can produce router 502s.
  A nonzero command exit is not the same as a transport failure.[router][daemon][mcp]
- Default `failedPodPolicy: Retain` keeps failed Pods; opt-in `Recreate` retries failed Pods with
  backoff, not successful one-shots. Container restart policy is a separate setting. Do not
  accidentally rerun model calls or side effects through retries.[api][controller]
- Give each allocation an owner, deadline, and explicit deletion path. SDK cleanup is convenience,
  not a durable guarantee: Python documents SIGTERM limitations and explicitly named claims are
  caller-owned. Use server-side expiry plus deliberate cleanup; account for PVC/reclaim policy,
  warm-pool replenishment, and output collection before deletion.[python][api][storage]
- A completed command in a long-lived daemon does not finish its Pod; finish-based claim TTL alone
  is insufficient there. Suspension is not cleanup, and client cancellation is not proof of
  rollback or exactly-once execution.[controller][router][api]

## Recommended first experiment

Use the whole-agent approach with one fresh workspace, a scoped provider credential, skills on
a shared read-only persistent volume, and an explicit deadline. A trusted operator provisions the workload; the agent itself
receives no allocation authority. Capture stdout/stderr, process exit code, and the final answer,
then delete the allocation and verify cleanup. No operator CRD or MCP integration is needed yet.

Success means one YAML definition becomes one isolated run with reproducible inputs and a durable
result—not merely a Ready Pod. This is a proposal, not an experiment performed during research.
Before implementation, choose direct one-shot Sandbox versus adapting the existing claim/dispatch
path, confirm image/build architecture and workspace staging, and validate model access, effective
egress, cleanup, and compatibility against the deployed controller. SDK package/image publication
was not independently checked; source availability alone is insufficient.

## Primary sources

[release]: https://github.com/kubernetes-sigs/agent-sandbox/releases/tag/v1.0.13
[overview]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/README.md
[api]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/docs/api.md
[threat]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/docs/security/threat_model.md
[assembly]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/k8s/kustomization.yaml
[deployment]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/k8s/controller.yaml
[core-rbac]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/k8s/rbac.generated.yaml
[extension-rbac]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/k8s/extensions-rbac.generated.yaml
[claim]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/extensions/controllers/sandboxclaim_controller.go
[controller]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/controllers/sandbox_controller.go
[network]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/extensions/controllers/sandboxtemplate_controller.go#L191-L265
[daemon]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/packages/sandboxd/USER_GUIDE.md
[process]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/packages/sandboxd/pkg/server/process.go#L97-L155
[router]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/sandbox-router/README.md
[python]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/clients/python/agentic-sandbox-client/README.md
[go]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/clients/go/README.md
[clients]: https://github.com/kubernetes-sigs/agent-sandbox/tree/6e91e34a435c820b91ca3130741d66e4a1c288ce/clients
[mcp]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/clients/integrations/mcp-server/README.md
[mcp-source]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/clients/integrations/mcp-server/k8s_agent_sandbox_mcp_server/server.py
[mcp-app]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/clients/integrations/mcp-server/k8s_agent_sandbox_mcp_server/app.py
[mcp-create]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/clients/integrations/mcp-server/k8s_agent_sandbox_mcp_server/tools/create_sandbox.py
[mcp-old]: https://github.com/kubernetes-sigs/agent-sandbox/blob/890de53a4dd18e35313173e6dc34d9559b1a9733/clients/integrations/mcp-server/k8s_agent_sandbox_mcp_server/server.py
[comparison]: https://github.com/kubernetes-sigs/agent-sandbox/compare/v1.0.11...v1.0.13
[gvisor-setup]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/examples/quickstart/gvisor.md
[kata-setup]: https://github.com/kubernetes-sigs/agent-sandbox/blob/6e91e34a435c820b91ca3130741d66e4a1c288ce/examples/quickstart/kata-containers.md
[gvisor]: https://gvisor.dev/docs/
[kata]: https://github.com/kata-containers/kata-containers/blob/main/docs/design/architecture/README.md
[netpol]: https://kubernetes.io/docs/concepts/services-networking/network-policies/
[storage]: https://kubernetes.io/docs/concepts/storage/persistent-volumes/#reclaiming
[local-readme]: ../../README.md
[local-main]: ../../src/main.rs
