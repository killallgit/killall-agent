# Shared skills volume: v1 proof

Status: proof passed; storage adoption and the read-only template mount are merged and deployed. Temporary proof Jobs were removed.
Tracking: `killall-agent-zy2` (inspection: `killall-agent-83p`).
Contract: [sandbox execution](sandbox-execution.md).

## Verified on 2026-12-05

- Laurel context `admin@laurel-k8s`, accessed only through the Laurel checkout's
  Devbox and context preflight.
- `gvisor` uses `runsc` and selects `laurel.lan/gvisor=true`. Both eligible nodes,
  `laurel-k8s-worker-4` and `laurel-k8s-worker-5`, are Ready.
- Existing sandbox pods run as UID/GID 1000, without service-account tokens.
  Their workspace claims are node-local RWO, not a multi-node shared skill store.
- All installed StorageClasses use local-path provisioning. Shared NFS uses
  statically bound PVs; gNASh-backed application/backup PVs are Bound with
  `nfsvers=4.0,hard,noatime`, RWX, and Retain.
- The user created `/volume1/LaurelNFS/data/agent-skills`, owned by their NAS
  account 1027:100, initially mode 2777 and empty. Because SSH uses that same
  owner, mode was tightened to 2755 without sudo or ownership changes. The
  trusted installer used UID/GID 1027:100; workers remained 1000:1000.
- Reading `/etc/exports` requires unavailable interactive sudo. Its configuration
  was not read or changed. Successful fresh NFS mounts and installation subsequently
  verified actual export access on both eligible gVisor nodes.
- Namespace policies permit DNS and opt-in public internet. No NAS egress rule
  was added: host kubelets mount NFS. The dedicated subdirectory mounted and
  passed real cross-node gVisor read-only tests.
- Published `skills` npm version is 1.10.1 and requires Node >=22.20.0. Official
  CLI documentation supports `--agent universal`, `--copy`, and explicit skills.
- GitHub trees currently contain 14 killall-skills and 40 mattpocock SKILL.md
  paths. Their directory basenames do not overlap. Installer discovery/name
  checks are still required; path counts are not proof of installed contents.

Sources: live Kubernetes metadata/configuration queries, read-only NAS metadata,
`homenet/docs/records/device--gnash-nas.md`, existing Laurel NFS manifests,
[CLI commands](https://github.com/vercel-labs/skills/blob/main/docs/commands.md),
[agent paths](https://github.com/vercel-labs/skills/blob/main/docs/agents.md),
and the public npm/Docker Hub registries. No Secret values or credentials read.

## Resources used

| Resource | Configuration |
| --- | --- |
| NAS directory | `/volume1/LaurelNFS/data/agent-skills`, owner 1027:100, mode 2755. Do not mount the parent export or any backup/application directory. |
| PV | `gnash-laurelnfs-agent-skills`; gNASh `10.0.1.11`, directory above; NFSv4.0, hard, noatime; RWX, Retain, empty StorageClass; prebound to the claim below. |
| PVC | `sandboxes/agent-skills`, empty StorageClass, explicit PV binding, nominal 1Gi. NFS capacity fields do not enforce a quota. |
| Inventory Job | `sandboxes/skills-inventory`, deadline 600 seconds, no retries, gvisor, UID/GID 1027:100, temporary storage only and no skill-volume mount; listed available skills before installation. |
| Installer Job | `sandboxes/skills-populate`, deadline 600 seconds, no retries, gvisor, UID/GID 1027:100; RW claim at `/shared`, umask 022, HOME/cache in temporary writable storage. |
| Read-test Jobs | `sandboxes/skills-read-worker-4` and `skills-read-worker-5`, one per eligible node through nodeSelector; gvisor, UID/GID 1000, RO claim at `/shared`, deadline 120 seconds, no retries. |
| Persistence Job | `sandboxes/skills-persistence-check`, same RO security settings, created after the first readers are removed. |

Every Job uses the restricted security settings: non-root, RuntimeDefault
seccomp, no privilege escalation, drop ALL capabilities, no service-account
mount, no `agent-env`/caller credentials. Only inventory and installation opt
into existing public-internet egress. Readers need no network access beyond namespace policy.
Do not change existing templates, warm pools, or interactive sandboxes. Run phases
sequentially: inventory review, installer completion, the two readers, reader
removal, persistence reader, then evidence capture and Job cleanup.

Use the official Node image (Node plus Git, verified by the installer's first
commands). Registry metadata currently resolves
`node:current-bookworm@sha256:9f86aa4ebc43c4d83c6c53ed61ec5b969a5204c6c59af9ff36a1d566b9b6218f`.
Recheck the stable tool/image selection before activation; fail if requirements
are missing rather than installing OS packages during startup.

## Installation performed

The user-created directory was verified empty and owned by the SSH account
before tightening its mode. No recursive ownership change or privileged NAS
access was needed. Future setup must inspect the actual ownership instead of
assuming a numeric user from another application.

First, in the inventory Job with a temporary working directory and HOME/cache:

```bash
umask 022
node --version
git --version
npx --yes skills@1.10.1 add killallgit/killall-skills --list
npx --yes skills@1.10.1 add JuliusBrussee/caveman --list
npx --yes skills@1.10.1 add mattpocock/skills --list
```

Review the inventory Job's logs before launching the installer; stop on
collisions rather than silently overwrite. Then, in the installer with working
directory `/shared`, HOME/cache in temporary storage, and umask 022, populate
the initially empty catalog:

```bash
npx --yes skills@1.10.1 add killallgit/killall-skills --agent universal --skill '*' --copy --yes
npx --yes skills@1.10.1 add JuliusBrussee/caveman --agent universal --skill caveman --copy --yes
npx --yes skills@1.10.1 add mattpocock/skills --agent universal --skill '*' --copy --yes
```

The installer and skill scripts are different: installation must not invoke any
skill-provided workflow/script. Do not use `skills use` or start Claude/Codex.
No automatic periodic updates or updates while proving a reader's contents.
Do not introduce plugin manifests, OCI bundles, or a custom version-retention system.

The volume contains native installer output:

```text
/shared/
├── .agents/skills/
│   ├── caveman/SKILL.md
│   ├── <skill>/SKILL.md
│   └── ...                # companion scripts/references/assets retained
└── skills-lock.json       # native installer metadata, not a new release system
```

Definitions select `file:///shared/.agents/skills/<skill>`. Verify every installed
link resolves inside mounted content; `--copy` does not justify assuming that.

## Acceptance and cleanup

1. Both reader Jobs find the expected catalog and produce the same content hash
   over the installed skill files. Verify companion files where the source has
   them, readability as UID 1000, and link containment.
2. Both mounts report read-only and reject writes. A dedicated harmless probe
   file writable by UID 1000 at the filesystem-permission level can distinguish
   an actual read-only mount from ordinary DAC denial; require EROFS.
3. Capture Job logs, delete the first readers, and launch the persistence reader.
   It must observe the same catalog/hash. Deleting a reader must not remove data.
4. Capture the persistence result and remove only the named inventory,
   installer, and test Jobs.
   Retain the PV, PVC, and NAS skill data. Reverting the proof must never delete
   the `sandboxes` namespace or existing sandbox claims/pods.

Once approved manifests have created the installer and first reader Jobs, the
following captures their completion evidence. It is not a provisioning command:

```bash
cd /Users/ryan/Code/archae0pteryx/laurel-k8s
devbox run -- bash -euc '
  ./scripts/assert-context.sh
  test "$(kubectl config current-context)" = admin@laurel-k8s
  for job in skills-populate skills-read-worker-4 skills-read-worker-5; do
    kubectl -n sandboxes wait --for=condition=complete "job/$job" --timeout=660s
    kubectl -n sandboxes logs "job/$job"
  done
'
```

Run inventory separately before the installer; remove the two initial readers
before creating/waiting on `skills-persistence-check`. Capture all logs before
explicitly deleting these five named Jobs, not their namespace or retained data.
The [probe source and generator](../validation/shared-skills/generate.py) are
preserved with [catalog unit tests](../validation/shared-skills/catalog.test.mjs).
All three unit tests passed, and strict client dry-run validation passed for
storage and all five Jobs before creation.

Before any apply/delete, run from the Laurel checkout through `devbox run --`,
assert its kubeconfig, and confirm `admin@laurel-k8s` in that same invocation.
Prepare/render/validate manifests offline before activation. Pause Falco alerts
around installer startup using the repository's existing bounded-silence task,
and resume afterward; do not disable Falco logging. Preserve evidence before
cleanup. No auto-merge, Git commit/push, or Argo sync is authorized by this note.

## Results

[Primary evidence](../validation/shared-skills/proof.json) records:

- 55 selected skills: 14 killall-skills, caveman, and 40 mattpocock skills;
  216 installed files including 161 companion files. Reviewed inventory had no
  selected-name collisions. No skill workflow/script was executed.
- Installer, readers on worker-4 and worker-5, and a new reader after both initial
  reader Jobs/pods were deleted all observed this identical content hash:
  `17c26487e2e897b39f282090c8b6bf214a96364e330a67aba8053fb02cb95013`.
- Both nodes and the persistence reader ran as UID 1000, observed mount flag
  `ro`, and received `EROFS` writing a deliberately mode-0666 test file. The
  temporary write-test file was removed afterward; actual skills were retained.
- All five temporary Jobs and their pods were removed. The RWX claim remains
  Bound to the Retain PV. Both pre-existing sandboxes remain Running/Ready.
- The proof's bounded Falco silence was expired without touching other silences.
  The inspected hour included nine `runsc` packet-socket events; no broad Falco
  exception was added. Review startup noise before repeated unsilenced rollouts.

The installer reported upstream critical audit findings affecting `catch-up`,
`end-session`, `git-janitor`, `lets-finish`, `session-eject`, `domain-modeling`,
`improve-codebase-architecture`, `setup-matt-pocock-skills`, and `chief-of-staff`.
[Captured findings](../validation/shared-skills/audit-warnings.json) are scanner
reports, not an independent verdict that the skills are malicious or safe.
Review them before enabling affected skills. Read-only packaging does not make
skill instructions safe to execute.

The [proof storage snapshot](../validation/shared-skills/storage.json) preserves
the initial setup. Subsequent GitOps adoption is now deployed:

- [Laurel #237](https://github.com/archae0pteryx/laurel-k8s/pull/237) tracks the
  existing PV/PVC with sync ordering and direct prune/deletion protection.
- [Agent-sandboxes #10](https://github.com/archae0pteryx/agent-sandboxes/pull/10)
  mounts the existing claim read-only at `/shared`, outside run-owned claims.
- [Deployment evidence](../validation/shared-skills/deployment.json) confirms
  Argo Synced/Healthy at both merge commits, unchanged PV/PVC IDs and specs,
  and an unchanged claimed agent pod. The replacement warm standby is Ready
  and reads all 55 skills/216 files as UID 1000 with the original content hash
  and a read-only mount. Catalog mounting does not enable every skill.
- The rollout's own Falco silence was expired. No Argo token was used: the
  rollout ran through a separate Devbox configuration without dotenv loading,
  and returned selected JSON fields rather than raw deployment-tool output.

The live storage definitions now belong to `laurel-k8s/apps/sandboxes/`; this
proof snapshot is not the authoritative GitOps deployment source.

This proof establishes shared skills storage only. Runner companion-resource
access, coding tools, Forgejo write restrictions, and the launcher remain separate
validation/implementation work; success here does not establish those behaviors.
