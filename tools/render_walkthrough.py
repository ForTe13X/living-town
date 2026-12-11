"""Mix inspected native-game footage with a log-reconciled cast and subtitles."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from common.proc_guard import DEFAULT_CAPTURE_TIMEOUT_S, run_bounded

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--root',type=Path,default=Path(__file__).resolve().parents[1])
parser.add_argument('--run',default='walkthrough02')
args=parser.parse_args()
root=args.root.resolve()
run=root/'local/reference/runs'/args.run
cast=root/'local/evidence/narration'
destination=root/'local/evidence'
destination.mkdir(parents=True,exist_ok=True)
manifest=json.loads((cast/'narration-manifest.json').read_text())
assert manifest['factualStatus']=='reconciled_finished_log', 'Narration is not reconciled to a finished run'
video=json.loads((run/'video-final.json').read_text())
audio=json.loads((run/'audio-start.json').read_text())
assert video['complete'] and video['encoderExit']==0 and not video['fault']
assert audio['status']==0
offset=(video['startedAtMillis']-audio['wallClockMillis'])/1000
assert offset>=0, 'Handle audio starting after video explicitly'
out=destination/'survival-lab-reference-cast.mp4'
command=['ffmpeg','-hide_banner','-y','-i',str(run/'native-gameplay.mp4'),
    '-ss',str(offset),'-i',str(run/'native-mixer.wav'),'-i',str(cast/'narration.wav'),
    '-i',str(cast/'captions.srt'),
    '-filter_complex',
    '[1:a]aformat=sample_rates=48000:channel_layouts=stereo,volume=0.22[game];'
    '[2:a]aformat=sample_rates=48000:channel_layouts=stereo,volume=0.85[voice];'
    '[game][voice]amix=inputs=2:duration=longest:normalize=0,alimiter=limit=0.95:level=0[mix]',
    '-map','0:v:0','-map','[mix]','-map','3:s:0','-c:v','copy','-c:a','aac','-b:a','192k',
    '-c:s','mov_text','-metadata:s:s:0','language=eng','-disposition:s:0','default',
    '-metadata','title=Survival Lab - original-game reference walkthrough and research cast',
    '-metadata','comment=Scripted Project Zomboid reference footage; partial Rust compatibility work, not a Bevy gameplay port or full parity proof.',
    '-t','480','-movflags','+faststart',str(out)]
with (destination/'render-walkthrough.log').open('w',encoding='utf-8') as log:
    run_bounded(command,timeout_s=DEFAULT_CAPTURE_TIMEOUT_S,stdout=log,stderr=subprocess.STDOUT,check=True)
shutil.copy2(cast/'captions.srt',destination/'survival-lab-reference-cast.srt')
probe=json.loads(run_bounded(['ffprobe','-v','error','-show_entries',
    'format=duration,size:stream=index,codec_name,width,height,sample_rate,channels','-of','json',str(out)],capture_output=True,text=True,check=True).stdout)
assert 479<=float(probe['format']['duration'])<=481
assert any(stream.get('codec_name')=='h264' for stream in probe['streams'])
assert any(stream.get('codec_name')=='aac' for stream in probe['streams'])
assert any(stream.get('codec_name')=='mov_text' for stream in probe['streams'])
result={'schemaVersion':1,'sourceRun':args.run,'output':str(out),'sha256':hashlib.sha256(out.read_bytes()).hexdigest(),
    'audioTrimSeconds':offset,'command':command,'probe':probe,
    'scope':'Original-game framebuffer footage with native mixer audio and authored narration. Bevy is a separate compatibility inspector. No candidate pixel/PCM parity is claimed.'}
result['sourceHashes']={str(path.relative_to(root)):hashlib.sha256(path.read_bytes()).hexdigest() for path in [run/'native-gameplay.mp4',run/'native-mixer.wav',cast/'narration.wav',cast/'captions.srt']}
(destination/'walkthrough-manifest.json').write_text(json.dumps(result,indent=2),encoding='utf-8')
print(json.dumps({'output':str(out),'duration':probe['format']['duration'],'bytes':probe['format']['size'],'sha256':result['sha256']}))
