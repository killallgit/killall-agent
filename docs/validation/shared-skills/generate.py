import json
import shlex
from pathlib import Path

root = Path(__file__).parent
image = 'node:current-bookworm@sha256:9f86aa4ebc43c4d83c6c53ed61ec5b969a5204c6c59af9ff36a1d566b9b6218f'
catalog = (root / 'catalog.mjs').read_text()
report = catalog + "\nconst result = inspectCatalog('/shared/.agents/skills');\nfor (const name of ['caveman', 'parse-dont-validate', 'tdd']) assert(result.names.includes(name), `Missing ${name}`);\nconsole.log('SKILLS_PROOF ' + JSON.stringify(result));\n"
report += 'assert.deepEqual(result.names, ' + (root / 'expected-names.json').read_text() + ');\n'
read_test = report + r"""
assert.equal(process.getuid(), 1000);
const mount = fs.readFileSync('/proc/self/mountinfo', 'utf8').split('\n').find(line => line.split(' ')[4] === '/shared');
assert(mount && mount.split(' ')[5].split(',').includes('ro'), 'Mount must be read-only');
assert.equal(fs.statSync('/shared/.read-only-probe').mode & 0o777, 0o666);
assert.throws(() => fs.appendFileSync('/shared/.read-only-probe', 'unexpected write'), { code: 'EROFS' });
console.log('READ_ONLY_PROOF uid=1000 mount=ro write=EROFS');
"""

def job(name, script, settings):
    reader = settings.get('reader', False)
    mounts = [{'name': 'temporary', 'mountPath': '/tmp'}]
    volumes = [{'name': 'temporary', 'emptyDir': {}}]
    if settings.get('shared'):
        mounts.append({'name': 'skills', 'mountPath': '/shared', 'readOnly': reader})
        volumes.append({'name': 'skills', 'persistentVolumeClaim': {'claimName': 'agent-skills', 'readOnly': reader}})
    spec = {
        'runtimeClassName': 'gvisor', 'restartPolicy': 'Never', 'automountServiceAccountToken': False,
        'securityContext': {'runAsNonRoot': True, 'runAsUser': 1000 if reader else 1027,
                            'runAsGroup': 1000 if reader else 100, 'seccompProfile': {'type': 'RuntimeDefault'}},
        'containers': [{'name': 'proof', 'image': image, 'workingDir': '/shared' if settings.get('shared') else '/tmp',
            'command': ['/bin/sh', '-ec', 'umask 022\nmkdir -p "$HOME"\n' + script],
            'env': [{'name': k, 'value': v} for k, v in {'HOME': '/tmp/home', 'NPM_CONFIG_CACHE': '/tmp/npm',
                    'GIT_TERMINAL_PROMPT': '0', 'CI': '1', 'NO_COLOR': '1'}.items()],
            'securityContext': {'allowPrivilegeEscalation': False, 'capabilities': {'drop': ['ALL']}},
            'resources': {'requests': {'cpu': '100m', 'memory': '128Mi'}, 'limits': {'cpu': '1', 'memory': '768Mi'}},
            'volumeMounts': mounts}], 'volumes': volumes}
    if settings.get('node'):
        spec['nodeSelector'] = {'kubernetes.io/hostname': settings['node']}
    labels = {'app.kubernetes.io/name': 'shared-skills-proof'}
    if not reader:
        labels['laurel.lan/internet'] = 'true'
    return {'apiVersion': 'batch/v1', 'kind': 'Job', 'metadata': {'name': name, 'namespace': 'sandboxes'},
            'spec': {'backoffLimit': 0, 'activeDeadlineSeconds': 120 if reader else 600,
                     'template': {'metadata': {'labels': labels}, 'spec': spec}}}

pv = {'apiVersion': 'v1', 'kind': 'PersistentVolume', 'metadata': {'name': 'gnash-laurelnfs-agent-skills'},
      'spec': {'capacity': {'storage': '1Gi'}, 'accessModes': ['ReadWriteMany'], 'persistentVolumeReclaimPolicy': 'Retain',
               'storageClassName': '', 'mountOptions': ['nfsvers=4.0', 'hard', 'noatime'],
               'claimRef': {'namespace': 'sandboxes', 'name': 'agent-skills'},
               'nfs': {'server': '10.0.1.11', 'path': '/volume1/LaurelNFS/data/agent-skills'}}}
pvc = {'apiVersion': 'v1', 'kind': 'PersistentVolumeClaim', 'metadata': {'name': 'agent-skills', 'namespace': 'sandboxes'},
       'spec': {'accessModes': ['ReadWriteMany'], 'storageClassName': '', 'volumeName': 'gnash-laurelnfs-agent-skills',
                'resources': {'requests': {'storage': '1Gi'}}}}
commands = 'node --version\ngit --version\n' + '\n'.join(
    f'npx --yes skills@1.10.1 add {source} --list' for source in
    ['killallgit/killall-skills', 'JuliusBrussee/caveman', 'mattpocock/skills'])
install = 'test "$(stat -c %u /shared)" = 1027\ntest "$(stat -c %a /shared)" = 2755\ntest ! -e /shared/.agents\nnode --version\ngit --version\n' + '\n'.join(
    f'npx --yes skills@1.10.1 add {source} --agent universal --skill {shlex.quote(skill)} --copy --yes'
    for source, skill in [('killallgit/killall-skills', '*'), ('JuliusBrussee/caveman', 'caveman'), ('mattpocock/skills', '*')])
install += '\nprintf "read-only probe\\n" > /shared/.read-only-probe\nchmod 0666 /shared/.read-only-probe\n'
install += 'node --input-type=module -e ' + shlex.quote(report)
objects = {'storage': {'apiVersion': 'v1', 'kind': 'List', 'items': [pv, pvc]},
           'skills-inventory': job('skills-inventory', commands, {}),
           'skills-populate': job('skills-populate', install, {'shared': True})}
for name, node in [('skills-read-worker-4', 'laurel-k8s-worker-4'), ('skills-read-worker-5', 'laurel-k8s-worker-5'),
                   ('skills-persistence-check', 'laurel-k8s-worker-4')]:
    objects[name] = job(name, 'node --input-type=module -e ' + shlex.quote(read_test), {'reader': True, 'shared': True, 'node': node})
(root / 'reader.mjs').write_text(read_test)
for name, obj in objects.items():
    (root / f'{name}.json').write_text(json.dumps(obj, indent=2) + '\n')
print('Generated storage and five scoped Jobs.')
