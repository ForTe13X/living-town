"""Cross-check the actual R0-R3 artifacts; this does not prove full game parity."""
import hashlib
import json
from pathlib import Path
import sys

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from common.proc_guard import run_bounded
from PIL import Image

root=Path(__file__).resolve().parents[1]
def read(relative):
    return json.loads((root/relative).read_text(encoding='utf-8-sig'))
def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

java=read('local/reference/oracle-manifest.json')
lua=read('local/lua_oracle/manifest.json')
assert java['vectors']==5417 and java['javaToJavaRuns']==3 and java['javaToJavaMismatches']==0
assert lua['vectors']==936 and lua['runs']==3 and lua['javaToJavaDifferences']==0
assert sha(root/'local/reference/oracle-vectors.jsonl')==java['corpusSha256']
assert sha(root/'local/lua_oracle/lua-vectors.jsonl')==lua['corpusSha256']
combined=root/'local/reference/combined-vectors.jsonl'
assert len(combined.read_text().splitlines())==6353
for build in ('debug','release'):
    result=read(f'local/reports/differential-{build}.json')
    assert result['vectors']==result['passed']==6353
    assert result['mismatches']==result['setupErrors']==0 and result['firstDivergence'] is None
    assert result['deliberateCorruptionDetected'] is True
    assert len(result['families'])==20 and all(row[0]==row[1] and row[2]==0 for row in result['families'].values())

coverage=read('docs/coverage/structural-summary.json')
assert coverage['totals']['classes']==5125 and coverage['totals']['methods']==57918 and coverage['totals']['nativeMethods']==392
assert all(coverage['selfChecks'].values())
observation=read('local/reference/observation-effects/comparison/comparison.json')
assert observation['successfulQueries']==78 and observation['unavailableQueries']==0
assert all(observation['repeatableWithinEachArm'].values())
assert observation['coarseOutcomeMismatches']==3 and observation['rawCrossArmDifferentKeys']==['core.version']
assert observation['nonIdentityQueryBoundary']['mismatches']==0

repeat=read('local/reference/runs/repeatability02/raw-repeatability-report.json')
assert {x['scene'] for x in repeat['sceneResults']}=={'stationary','inventory','door_zombie'}
assert repeat['exactParityClaim'] is False and len(repeat['unresolvedInputs'])>=4
for scene in repeat['sceneResults']:
    assert len(scene['captures'])==len(scene['observedStates'])==len(scene['pairs'])==3
    assert scene['variedObservedStateFields']==['multiplier']
    for item in scene['captures']:
        image=Path(item['png'])
        assert sha(image)==item['fileSha256']
        with Image.open(image) as png:
            assert png.size==(1920,1080)
            assert hashlib.sha256(png.convert('RGBA').tobytes()).hexdigest()==item['rgbaSha256']
        audio=item['audio']
        assert sha(Path(audio['path']))==audio['fileSha256']
        assert audio['samples']>0 and audio['nonzeroSamples']>0 and audio['channels']==6 and audio['sampleRate']==32000
    assert not any(pair['rawPixelsEqual'] or pair['rawPcmEqual'] for pair in scene['pairs'])

cast=read('local/evidence/walkthrough-manifest.json')
output=Path(cast['output'])
assert sha(output)==cast['sha256']
assert 479<float(cast['probe']['format']['duration'])<481
assert {s['codec_name'] for s in cast['probe']['streams']}=={'h264','aac','mov_text'}
narration=read('local/evidence/narration/narration-manifest.json')
validation=read('local/evidence/narration/validation.json')
assert narration['factualStatus']=='reconciled_finished_log'
assert validation['status']=='passed' and validation['chapterMarkers']==12 and validation['healthAtInspection']==0
assert validation['captionSegments']==110 and not validation['subtitleOverlap'] and not validation['clipOverlap']
assert sha(root/'local/evidence/narration/narration.wav')==validation['wavSha256']
assert len(cast['sourceHashes'])==4
for relative,digest in cast['sourceHashes'].items():
    assert sha(root/relative)==digest
screens=list((root/'local/evidence/bevy-final').glob('*.png'))
assert screens
with Image.open(screens[0]) as screenshot:
    assert screenshot.width>=1200 and screenshot.height>=700
if (root / '.git').exists():
    tracked=run_bounded(['git','ls-files'],cwd=root,capture_output=True,text=True,check=True).stdout.splitlines()
else:
    tracked=[]
assert not any(Path(path).suffix.lower() in {'.jar','.dll','.class','.mp4','.wav','.png'} for path in tracked)
log=(root/'local/verify-command.log').read_text(encoding='utf-8-sig')
assert '0 failed' in log and '"passed": 6353' in log and '"mismatches": 0' in log
report={'status':'passed','completedMilestones':['R0','R1','R2','R3'],'laterMilestones':['R4','R5','R6','R7'],
    'vectors':6353,'families':20,'debugAndReleaseExact':True,'referenceSceneRawRepeatability':False,
    'referenceSceneQualification':'Measured raw differences with explicit unresolved inputs, as allowed by R0; not exact whole-state replay',
    'rawObservationVersionDifferences':3,'castSeconds':float(cast['probe']['format']['duration']),
    'castSha256':cast['sha256'],'fullGameParity':False,'mediaInspectedSeparately':True,
    'note':'This script checks artifact consistency. Requirement-level completion and visual inspection remain coordinator responsibilities.'}
(root/'local/evidence/checkpoint-audit.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
print(json.dumps(report))
