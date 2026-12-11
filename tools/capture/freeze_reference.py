"""Hash acquired reference files and record environment, without modifying them."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import time

p = argparse.ArgumentParser()
p.add_argument('--source', default=r'D:\Dev\Bevy\Project.Zomboid.v42.22.2')
p.add_argument('--output', default=r'D:\Dev\Bevy\survival-lab\local\reference\content-manifest.json')
a = p.parse_args()
source = Path(a.source).resolve()
started = time.time()
entries = []
for path in sorted(source.rglob('*')):
    if not path.is_file():
        continue
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    entries.append({'path': path.relative_to(source).as_posix(), 'bytes': path.stat().st_size, 'sha256': digest.hexdigest()})
result = {'schema': 1, 'source': str(source), 'platform': platform.platform(), 'machine': platform.machine(),
          'timezone': list(time.tzname), 'locale': {k: os.environ.get(k) for k in ('LANG', 'LC_ALL')},
          'files': entries, 'totalBytes': sum(x['bytes'] for x in entries), 'durationSeconds': time.time() - started}
output = Path(a.output)
output.parent.mkdir(parents=True, exist_ok=True)
output.write_text(json.dumps(result, indent=2), encoding='utf-8')
print(json.dumps({'files': len(entries), 'bytes': result['totalBytes'], 'seconds': result['durationSeconds'], 'output': str(output)}))
