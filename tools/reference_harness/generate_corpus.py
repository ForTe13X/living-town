"""Generate private fixtures by executing original method slices, three times."""
from pathlib import Path
import argparse
from collections import Counter
import hashlib
import json
import random
import struct
import sys
import time

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded
from build_oracle import build


def fh(value):
    return struct.pack('>f', value).hex()


def cases():
    rng = random.Random(421122)
    rows = []
    counts = Counter()
    def add(family, data, name=None):
        counts[family] += 1
        rows.append({'family':family, 'case':name or f'{family}-{counts[family]:04d}', 'input':data})
    ints = [0,1,-1,2,-2,31,32,33,63,64,65,-32,-33,2147483647,-2147483648,10000]
    longs = [0,1,-1,9223372036854775807,-9223372036854775808,2147483648,-2147483649,100000000000]
    for op in ['iadd','isub','imul','idiv','irem']:
        for a in ints:
            for b in ints[:5]+ints[-3:]:add('numeric',{'op':op,'a':str(a),'b':str(b)})
    for op in ['ishl','ishr','iushr']:
        for a in ints:
            for b in [-65,-33,-32,-1,0,1,31,32,33,63,64,65]:add('numeric',{'op':op,'a':str(a),'b':str(b)})
    for op in ['ladd','lsub','lmul','ldiv','lrem']:
        for a in longs:
            for b in longs:add('numeric',{'op':op,'a':str(a),'b':str(b)})
    for op in ['lshl','lshr','lushr']:
        for a in longs:
            for b in [-129,-65,-64,-1,0,1,63,64,65,127]:add('numeric',{'op':op,'a':str(a),'b':str(b)})
    floats = ['00000000','80000000','00000001','80000001','3f800000','bf800000','7f800000','ff800000','7fc00000','ffc12345','7fa00001','4effffff','4f000000','cf000000','5f000000','df000000','3f000000','3effffff']
    doubles = ['0000000000000000','8000000000000000','0000000000000001','3ff0000000000000','bff0000000000000','7ff0000000000000','fff0000000000000','7ff8000000000000','fff812345678abcd','7ff0000000000001','43e0000000000000','c3e0000000000000']
    for op in ['fmin','fmax']:
        for a in floats:
            for b in floats:add('numeric',{'op':op,'a':a,'b':b})
    for op in ['dmin','dmax']:
        for a in doubles:
            for b in doubles:add('numeric',{'op':op,'a':a,'b':b})
    for op in ['f2i','f2l']:
        for a in floats+[f'{rng.getrandbits(32):08x}' for _ in range(100)]:add('numeric',{'op':op,'a':a})
    for op in ['d2i','d2l']:
        for a in doubles+[f'{rng.getrandbits(64):016x}' for _ in range(100)]:add('numeric',{'op':op,'a':a})
    strings = [None,[],[0],[65],[0,65,0],[20013,25991],[55357,56832],[55296],[56320],[65,55296,66],list(range(128)),[65535,65279,13,10]]
    for units in strings:
        if units is not None:add('numeric',{'op':'string_hash','units':units})
        for family in ['string_stream','string_buffer']:add(family,{'units':units})
    for length in [32767,32768,65536,65537]:
        add('string_buffer',{'units':[65]*length},f'buffer-length-{length}')
        add('string_stream',{'units':[65]*length},f'stream-length-{length}')
    for raw in ['','00','0001','000141','0002c080','0003eda080','ffff','8000','00000000','00000001','000000010041','00010001']:
        for family in ['string_stream','string_buffer']:add(family,{'mode':'decode','hex':raw})

    for seed in [0,1,-1,42,9223372036854775807,-9223372036854775808]+[rng.randrange(-(1<<63),1<<63) for _ in range(30)]:
        ops=[]
        for bound in [1,2,3,16,31,10000,1073741825,2147483647,0,-1]:ops.append({'op':'nextInt','bound':str(bound)})
        for _ in range(20):ops.extend([{'op':'nextInt'},{'op':'nextLong'},{'op':'nextFloat'},{'op':'nextDouble'},{'op':'nextBoolean'}])
        ops.extend([{'op':'nextBytes','count':v} for v in [0,1,3,4,5,17]])
        ops.extend([{'op':'pzNextInt','bound':str(v)} for v in [0,-1,1,5,2147483647]])
        ops.extend([{'op':'pzNextLong','bound':str(v)} for v in [0,-1,4294967296,4294967297,9223372036854775807]])
        ops.extend([{'op':'pzRangeInt','min':str(a),'max':str(b)} for a,b in [(5,5),(10,-3),(-3,10),(-2147483648,2147483647),(0,1)]])
        ops.extend([{'op':'pzRangeLong','min':str(a),'max':str(b)} for a,b in [(5,5),(10,-3),(0,4294967296),(-9223372036854775808,9223372036854775807)]])
        ops.extend([{'op':'pzRangeFloat','min':a,'max':b} for a,b in [('00000000','80000000'),('3f800000','bf800000'),('00000000','3f800000'),('7fc00000','3f800000')]])
        add('random',{'seed':str(seed),'pz_id':9998,'ops':ops})
    for bits in floats+[fh(v) for v in [1.005,1.0049,1.0051,-1.005,-1.995,49.995,50.005,0.00499,0.005,21474836.0]]+[f'{rng.getrandbits(32):08x}' for _ in range(700)]:add('cent',{'value':bits})
    for cap in [-2147483648,-5,-1,0,1,3,4,49,50,51,99,100,101,999,1000,1001,5000,2147483647]:
        for occupied in [False,True]:
            for vehicle,containing in [(False,False),(True,False),(False,True),(True,True)]:
                data={'capacity':cap,'occupied':occupied,'vehicle':vehicle,'containing':containing}
                add('capacity',data)
                for org,disorg in [(False,False),(True,False),(False,True),(True,True)]:add('effective_capacity',{**data,'organized':org,'disorganized':disorg})
    for parent in ['object','none','character','corpse']:
        for floor in [False,True]:
            for actor in [False,True]:add('effective_capacity',{'capacity':45,'parent':parent,'floor':floor,'actor_present':actor,'organized':True})
    for max_time in [-2,-1,0,1,2,60,2147483647]:
        for bits in ['c0000000','bf800000','00000000','3f800000','7fc12345','7f800000','80000000']:
            initial={'current':bits,'last':'bf800000','prev':'00000000','delta':'3eaaaaab','max':max_time,'wait':False,'started':True,'force_stop':True,'force_complete':True}
            steps=[{'op':'update','multiplier':v} for v in ['3f800000','00000000','00000000','3f000000','bf800000','7f800000']]
            steps += [{'op':'force_stop'},{'op':'force_complete'},{'op':'reset'},{'op':'set_delta','value':'3fc00000'},{'op':'wait','wait':True},{'op':'update','multiplier':'3f800000'},{'op':'wait','wait':False},{'op':'reset_delta'},{'op':'start'}]
            add('base_action',{'initial':initial,'steps':steps})
    for primary in ['00000000','80000000','3f800000','bf800000','3f000000','bf000000','7fc00000','7f800000','ff800000']:
        for secondary in ['00000000','3f800000','bf800000','3f000000','7fc00000']:add('body_multiplier',{'primary':primary,'secondary':secondary})
    for skin in [19.999,20,20.001,25,32.999,33,33.001,36,0,-10]:
        for part in ['hand','forearm','upperarm','other']:add('thermal_action',{'nodes':[{'skin':fh(skin),'surface':fh(.25),'part':part}]})
    for _ in range(30):
        nodes=[{'skin':fh(rng.uniform(10,40)),'surface':fh(rng.random()),'part':rng.choice(['hand','forearm','upperarm','other'])} for _ in range(12)]
        add('thermal_action',{'nodes':nodes});add('thermal_action',{'nodes':nodes[::-1]})
    for last_id in [0,1,-1,127,-128]:
        for duration in [100.75,-1,0,0.99,2147483648.0]:
            add('net_action',{'last_id':last_id,'start_ms':'1000','duration':fh(duration),'fallback_ms':'600','steps':[{'op':'update','now_ms':'5000','perform':True},{'op':'accept'},{'op':'update','now_ms':'1099','perform':True},{'op':'update','now_ms':'1100','perform':True},{'op':'update','now_ms':'1600','perform':False},{'op':'update','now_ms':'5000','perform':True}]})
    add('net_action',{'last_id':0,'start_ms':'9223372036854775800','duration':fh(100),'fallback_ms':'500','steps':[{'op':'accept'},{'op':'update','now_ms':'0','perform':True},{'op':'set_time','start_ms':'0','duration':'7f800000','fallback_ms':'1000'},{'op':'reject'}]})
    for parent in ['object','none','character','corpse','trough','mannequin']:
        add('inventory_trace',{'containers':[{'name':'source','id':100,'parent':parent},{'name':'target','id':101,'parent':parent}], 'items':[{'key':'water','id':1,'owner':'source'},{'key':'cloth','id':2,'owner':'source'}], 'ops':[{'op':'add','container':'target','item':'water'},{'op':'add','container':'target','item':'water'},{'op':'remove','container':'source','item':'water'},{'op':'remove','container':'target','item':'water'},{'op':'add','container':'source','item':'water'},{'op':'add','container':'target','item':'cloth'}]})
    add('inventory_trace',{'containers':[{'name':'bag','id':9,'parent':'object'},{'name':'crate','id':10,'parent':'object','containing':'bagitem'}], 'items':[{'key':'bagitem','id':9,'owner':'bag'},{'key':'alias','id':9},{'key':'free','id':10}], 'ops':[{'op':'add','container':'crate','item':'bagitem'},{'op':'add','container':'bag','item':'alias'},{'op':'add','container':'crate','item':'free'},{'op':'add','container':'crate','item':None}]})
    add('inventory_trace',{'current_cell':False,'containers':[{'name':'a','id':100,'parent':'object'}], 'items':[{'key':'first','id':3},{'key':'alias','id':3}], 'ops':[{'op':'add','container':'a','item':'first'},{'op':'add','container':'a','item':'alias'},{'op':'remove','container':'a','item':'alias'},{'op':'remove','container':'a','item':'first'}]})
    add('inventory_trace',{'containers':[{'name':'a','id':-1,'parent':'object'}],'items':[{'key':'sentinel','id':-1}],'ops':[{'op':'add','container':'a','item':'sentinel'}]},'chain-minus-one-id-bypass')
    add('inventory_trace',{'containers':[{'name':'a','id':7,'parent':'object'}],'items':[{'key':'match','id':7}],'ops':[{'op':'add','container':'a','item':'match'}]},'chain-container-id-match')
    add('inventory_trace',{'containers':[{'name':'a','id':100,'parent':'none','containing':'itemb'},{'name':'b','id':101,'parent':'none','containing':'itema'}],'items':[{'key':'itema','id':1,'owner':'a'},{'key':'itemb','id':2,'owner':'b'},{'key':'free','id':3}],'ops':[{'op':'add','container':'a','item':'free'},{'op':'remove','container':'a','item':'free'}]},'chain-visited-cycle-break')
    add('inventory_trace',{'containers':[{'name':'actor','id':100,'parent':'character'},{'name':'bag','id':101,'parent':'none','containing':'bagitem'},{'name':'crate','id':102,'parent':'object'}],'items':[{'key':'bagitem','id':20,'owner':'actor'},{'key':'water','id':21,'owner':'bag'}],'ops':[{'op':'add','container':'crate','item':'water'},{'op':'add','container':'bag','item':'water'},{'op':'remove','container':'actor','item':'bagitem'},{'op':'remove','container':'bag','item':'water'}]},'nested-bag-character-hands-ancestor')
    for mode in ['offline','asleep','server','server_fast','client','client_fast','client_fast_outgame']:
        for minutes in [0,30,60,1440]:
            for freeze in [False,True]:
                data={'server':mode.startswith('server'),'client':mode.startswith('client'),'player_present':True,'all_asleep':mode=='asleep','lock_fps':60,'server_fast':mode=='server_fast','client_fast':mode.startswith('client_fast'),'ingame':mode!='client_fast_outgame','fast_forward':'403e000000000000','minutes_per_day':fh(minutes),'multiplier':fh(1.6),'fps_multiplier':fh(.8),'bias':fh(1.3),'per_object':fh(.6),'slow_motion':fh(.5),'time_of_day':fh(6.9999),'nights':3,'freeze':freeze}
                add('time_multiplier',data)
    for time_of_day in [0,6.999999,7,7.000001,23.999,24,-1]:
        for nights in [-1,0,1,2147483647]:add('time_multiplier',{'time_of_day':fh(time_of_day),'nights':nights})
    for fps in [0,1,30,60,-1]:add('time_multiplier',{'player_present':True,'all_asleep':True,'lock_fps':fps,'time_of_day':'80000000','freeze':True})
    for lo,hi,default in [(0,1,0),(0,100,0),(-1,1,0),(0,1,1)]:
        for initial in [None]+floats:
            steps=[{'op':op,'value':value} for op,value in [('set',fh(.3)),('remove',fh(.1)),('add',fh(1000)),('remove',fh(1000)),('set','7fc12345'),('add','3f800000'),('reset','00000000'),('set','80000000'),('set','00000000')]]
            add('stats_trace',{'min':fh(lo),'max':fh(hi),'default':fh(default),'initial':initial,'steps':steps})
    for stat in ['THIRST','PAIN']:
        for initial in [None,fh(.7),fh(99),fh(-1),'7fc12345']:
            add('stats_trace',{'stat':stat,'initial':initial,'steps':[{'op':'remove','value':fh(.1)},{'op':'add','value':fh(10)},{'op':'remove','value':fh(100)},{'op':'reset'},{'op':'set','value':'7fc12345'}]})
    for uses in [-2147483648,-1,0,1,2,3]:
        for disappear in [False,True]:
            for replacement in [None,'Empty','Other.Empty']:
                for parent in ['object','character','none']:
                    add('item_use',{'uses':uses,'disappear':disappear,'replace_on_use':replacement,'owned':True,'module':'Test','favorite':True,'model_index':4,'colors':[fh(.2),fh(.4),fh(.6)],'factory_success':True,'server':True,'parent':parent,'steps':[{'force':False,'ignore_replace':False,'sync':True},{'force':False,'ignore_replace':False,'sync':True},{'force':True,'ignore_replace':False,'sync':True}]})
    for owned in [False,True]:
        for factory in [False,True]:
            for server in [False,True]:
                add('item_use',{'uses':2,'disappear':True,'replace_on_use':'Empty','owned':owned,'module':'Test','favorite':False,'model_index':0,'colors':[fh(1),fh(0),fh(0)],'factory_success':factory,'server':server,'parent':'character','steps':[{'force':False,'ignore_replace':True,'sync':False},{'force':False,'ignore_replace':False,'sync':False}]})
    for weapon in [False,True]:
        for uses in [0,1,2]:
            add('item_use',{'uses':uses,'hand_weapon':weapon,'disappear':True,'replace_on_use':None,'owned':True,'module':'Test','favorite':False,'model_index':0,'factory_success':False,'server':False,'parent':'character','steps':[{'force':False,'ignore_replace':False,'sync':True},{'force':False,'ignore_replace':False,'sync':False}]})
    for client in [False,True]:
        for custom in [False,True]:
            for valid in ['true','false','number','nil']:
                for max_time in [-1,0,3]:
                    add('lua_action',{'client':client,'custom_sync':custom,'valid_return':valid,'initial':{'max':max_time,'current':'c0000000','last':'bf800000','prev':'00000000','delta':'3e800000'},'steps':[{'op':'valid'},{'op':'start'},{'op':'update','multiplier':'3f800000','net_duration':101},{'op':'update','multiplier':'3f000000','done':True},{'op':'perform'},{'op':'complete'},{'op':'stop'}]})
    add('lua_action',{'client':True,'custom_sync':False,'valid_return':'true','initial':{'max':-1},'steps':[{'op':'stop'},{'op':'start'},{'op':'update','net_duration':200,'looped':True},{'op':'update','net_duration':-1,'rejected':True},{'op':'stop'},{'op':'update','net_duration':41,'done':True}]})
    for duration in [-1,0,1,19,20,21,2147483647]:
        for looped in [False,True]:
            add('lua_action',{'client':True,'custom_sync':False,'valid_return':'true','initial':{'max':-1},'steps':[{'op':'start'},{'op':'update','net_duration':duration,'looped':looped,'done':True,'rejected':True},{'op':'complete'},{'op':'stop'}]})
    dh=lambda value:struct.pack('>d',value).hex()
    for server in [False,True]:
        for value in [-1,-1.000000001,0,.1,1.0000000596046448,100,1e40]:
            for adjust in [False,True]:
                for complete in ['true','false','nil']:
                    add('net_duration',{'action_present':True,'server':server,'success':True,'duration':dh(value),'adjust_success':adjust,'adjusted':dh(value*.75),'complete_result':complete})
    add('net_duration',{'action_present':False,'server':True,'success':True,'duration':dh(5),'adjust_success':True,'adjusted':dh(4),'complete_result':'true'})
    add('net_duration',{'action_present':True,'server':True,'success':False,'duration':dh(5),'adjust_success':True,'adjusted':dh(4),'complete_result':'false'})
    return rows


def run(root, jar, repeats=3):
    classes=build(root,jar)
    java=jar.parent/'jre64/bin/java.exe'
    corpus=cases()
    payload=''.join(json.dumps(row,ensure_ascii=True,separators=(',',':'))+'\n' for row in corpus)
    command=[str(java),'--add-opens','java.base/java.util=ALL-UNNAMED','-cp',str(classes),'Oracle']
    runs=[]
    for repeat in range(repeats):
        start=time.monotonic()
        result=run_bounded(command,timeout_s=240,input=payload,encoding='utf-8',capture_output=True,check=True)
        outputs=[json.loads(line) for line in result.stdout.splitlines() if line.startswith('{')]
        errors=[(i,row) for i,row in enumerate(outputs) if 'oracle_error' in row]
        if errors:
            (root/'local/reference_harness/oracle-errors.txt').write_text(result.stderr,encoding='utf-8')
            raise RuntimeError(f'Oracle setup/evaluation failures: {[(corpus[i],e) for i,e in errors[:3]]}')
        assert len(outputs)==len(corpus),(len(outputs),len(corpus),result.stderr)
        runs.append(outputs)
        print(f'Java run {repeat+1}: {len(outputs)} vectors in {time.monotonic()-start:.2f}s')
    for repeat in range(1,len(runs)):
        for idx,(left,right) in enumerate(zip(runs[0],runs[repeat])):
            if left!=right:raise AssertionError(('reference_not_repeatable',corpus[idx],left,right))
    output=root/'local/reference'
    output.mkdir(parents=True,exist_ok=True)
    vector_path=output/'oracle-vectors.jsonl'
    with vector_path.open('w',encoding='utf-8',newline='\n') as stream:
        for row,result in zip(corpus,runs[0]):stream.write(json.dumps({**row,**result},separators=(',',':'),ensure_ascii=True)+'\n')
    projection=json.loads((root/'local/reference_harness/projection-manifest.json').read_text())
    manifest={'schemaVersion':1,'command':command,'jarSha256':projection['sourceJarSha256'],
        'corpusSha256':hashlib.sha256(vector_path.read_bytes()).hexdigest(),
        'vectors':len(corpus),'byFamily':dict(Counter(row['family'] for row in corpus)),
        'javaToJavaRuns':repeats,'javaToJavaMismatches':0,'candidateParityTested':False,
        'projection':projection,'limitations':projection['limitations']}
    (output/'oracle-manifest.json').write_text(json.dumps(manifest,indent=2),encoding='utf-8')
    definition_result=run_bounded(command,timeout_s=120,input=json.dumps({'family':'stat_definitions','input':{}})+'\n',encoding='utf-8',capture_output=True,check=True)
    definitions=json.loads(definition_result.stdout.strip())
    assert 'expected' in definitions,definitions
    (output/'stat-definitions.json').write_text(json.dumps({'jarSha256':projection['sourceJarSha256'],
        'boundary':'Actual CharacterStat static initializer, registration and getters',**definitions['expected']},indent=2),encoding='utf-8')
    print(json.dumps({'path':str(vector_path),'vectors':len(corpus),'byFamily':manifest['byFamily'],'javaToJavaMismatches':0}))


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root',type=Path,default=Path(__file__).resolve().parents[2])
    parser.add_argument('--jar',type=Path,default=Path(r'D:\Dev\Bevy\Project.Zomboid.v42.22.2\projectzomboid.jar'))
    parser.add_argument('--repeats',type=int,default=3)
    args=parser.parse_args()
    run(args.root,args.jar,args.repeats)
