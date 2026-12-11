"""Compare ordinary-mod coarse outcomes with and without the capture JVM agent."""
import argparse
import hashlib
import json
from pathlib import Path


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('runset',type=Path)
    parser.add_argument('--trials',type=int,default=3)
    args=parser.parse_args()
    root=args.runset.resolve()
    runs=[]
    for arm in ['uninstrumented','instrumented']:
        for trial in range(1,args.trials+1):
            directory=root/f'{arm}-{trial}'
            launch=json.loads((directory/'launch.json').read_text(encoding='utf-8-sig'))
            rows=[json.loads(line) for line in (directory/'observation-probe.jsonl').read_text(encoding='utf-8-sig').splitlines() if line.strip()]
            assert len(rows)==13 and len({row['key'] for row in rows})==13
            stdout=(directory/'stdout.log').read_text(encoding='utf-8',errors='replace')
            markers=[line for line in stdout.splitlines() if 'REFERENCE_AGENT instrumented' in line]
            assert bool(markers)==(arm=='instrumented'),(arm,trial,markers)
            assert 'OBSERVATION_PROBE completed 13' in stdout
            command_files=list((directory/'agent/commands').glob('*'))
            assert not command_files,('capture commands must remain empty',command_files)
            normalized=[{k:row[k] for k in ['key','status','value'] if k in row} for row in rows]
            canonical=json.dumps(normalized,sort_keys=True,separators=(',',':')).encode()
            runs.append({'arm':arm,'trial':trial,'pid':launch['pid'],
                'rows':normalized,'rawProbeSha256':digest(directory/'observation-probe.jsonl'),
                'coarseOutcomeSha256':hashlib.sha256(canonical).hexdigest(),
                'stdoutSha256':digest(directory/'stdout.log'),'stderrSha256':digest(directory/'stderr.log'),
                'launchSha256':digest(directory/'launch.json'),'probeSha256':launch['probeSha256'],
                'postRunOptionsSha256':digest(directory/'cache/options.ini'),
                'agentSha256':launch['agentSha256'],'instrumentationMarkers':markers,
                'fileWriterAvailable':'OBSERVATION_PROBE writer_available true' in stdout})
    assert len({run['probeSha256'] for run in runs})==1
    assert len({run['agentSha256'] for run in runs})==1
    assert len({run['postRunOptionsSha256'] for run in runs})==1
    baseline=runs[0]['rows']
    differences=[]
    for run in runs[1:]:
        for index,(expected,actual) in enumerate(zip(baseline,run['rows'])):
            if expected!=actual:differences.append({'arm':run['arm'],'trial':run['trial'],'index':index,'expected':expected,'actual':actual})
    baseline_args=json.loads((root/'uninstrumented-1/launch.json').read_text(encoding='utf-8-sig'))['args']
    for run in runs:
        launch=json.loads((root/f"{run['arm']}-{run['trial']}"/'launch.json').read_text(encoding='utf-8-sig'))
        # Cache directory is deliberately distinct for every fresh process.
        common=[arg for arg in launch['args'] if not arg.startswith('-javaagent:') and not arg.startswith('-cachedir=')]
        base=[arg for arg in baseline_args if not arg.startswith('-cachedir=')]
        assert common==base,('Unexpected JVM/configuration difference',run['arm'],run['trial'])
    raw_cross_keys=sorted({diff['actual']['key'] for diff in differences})
    non_identity_differences=[diff for diff in differences if diff['actual']['key']!='core.version']
    within_arm={arm:len({run['coarseOutcomeSha256'] for run in runs if run['arm']==arm})==1 for arm in ['uninstrumented','instrumented']}
    result={'schemaVersion':1,'scope':'Original full-game JVM main-menu scalar/content observations through an identical ordinary local mod; instrumented arm adds only the ReferenceAgent JVM flag, apart from distinct private cache paths.',
        'runs':runs,'queriesPerRun':13,'processes':len(runs),'successfulQueries':sum(row['status']=='ok' for run in runs for row in run['rows']),
        'unavailableQueries':sum(row['status']!='ok' for run in runs for row in run['rows']),
        'differences':differences,'coarseOutcomeMismatches':len(differences),
        'firstDivergence':differences[0] if differences else None,
        'sourceProbeSha256':runs[0]['probeSha256'],'captureAgentSha256':runs[0]['agentSha256'],
        'allCoarseOutcomeHashesEqual':len({run['coarseOutcomeSha256'] for run in runs})==1,
        'repeatableWithinEachArm':within_arm,'rawCrossArmDifferentKeys':raw_cross_keys,
        'nonIdentityQueryBoundary':{'excludedKey':'core.version','keys':12,'observations':12*len(runs),'mismatches':len(non_identity_differences),'differences':non_identity_differences,'scope':'Separate named sub-boundary; raw version mismatches above remain part of the full comparison.'},
        'limits':['The ordinary mod is present in both arms; this is not a mod-free baseline.',
            'Only the listed scalar/content query results and order are compared, as returned strings; no timing, raw float bits, framebuffer, PCM, world state or whole-engine equivalence is claimed.',
            'getFileWriter was unavailable at this main-menu boundary; results were captured from the normal game logger in both arms.',
            'Unavailable-query raw errors remain in logs but only capability status participates in normalized comparison; all admitted final queries succeeded.',
            'No capture/video/audio/input commands were submitted to the agent; this isolates the passive hook/loading overhead, not active recording overhead.']}
    (root/'comparison.json').write_text(json.dumps(result,indent=2),encoding='utf-8')
    print(json.dumps({'runs':len(runs),'successfulQueries':result['successfulQueries'],'unavailableQueries':result['unavailableQueries'],'rawMismatches':len(differences),'sameHashes':result['allCoarseOutcomeHashesEqual'],'repeatableWithinEachArm':within_arm,'nonIdentityMismatches':len(non_identity_differences),'output':str(root/'comparison.json')}))
    if differences:raise SystemExit(1)


if __name__=='__main__':main()
