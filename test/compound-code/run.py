"""Use only on isolated macOS test bundles. See README for the prerequisites."""
import sys, subprocess, json, os, time, shutil, plistlib
from pathlib import Path
w, label, model, cases, *modes = sys.argv[1:]
w=Path(w).resolve()
app=w/(model+'.app')/'Contents'
assert plistlib.loads((app/'Info.plist').read_bytes())['CFBundleIdentifier'].startswith('com.mrtalecky.memorytrial')
assert subprocess.check_output(['git','-C',str(w/'click'),'rev-parse','HEAD'],text=True).strip()=='934813e4d421071a1b3db3973c02fe2721359a6e'
def phase(name,repo,out):
    log=out/name
    start=time.monotonic()
    env=dict(os.environ,MEMORY_PROJECT=str(repo),MEMORY_TRIAL=f'{model}/{mode}/{case}/{name}',PYTHONDONTWRITEBYTECODE='1')
    code='normal'
    with log.open('x') as stream:
        proc=subprocess.Popen([str(app/'MacOS/annacode')],stdout=stream,stderr=subprocess.STDOUT,env=env)
        while proc.poll() is None:
            if time.monotonic()-start>240:
                code='timeout'
            elif case in ('restart','changed') and name=='first' and '"tool":"replace_text","status":"succeeded"' in log.read_text(errors='replace'):
                code='interrupted'
            else:
                time.sleep(.04)
                continue
            proc.kill()
            proc.wait()
            break
    seconds=round(time.monotonic()-start,1)
    print(out.name,name,seconds,code,proc.returncode,flush=True)
    (out/(name+'.json')).write_text(json.dumps(dict(seconds=seconds,exit=proc.returncode,code=code)))
    return code
for case in cases.split(','):
    for mode in modes or ['standard','guided','auto']:
        out=w/label/f'{model}-{case}-{mode}'
        out.mkdir(parents=True)
        project=out/'repo'
        shutil.copytree(w/'click/examples/naval',project)
        shutil.copy(Path(__file__).with_name('speed_case.py'),project/'test_speed.py')
        (project/'requirements.txt').write_text('click==8.1.8\n')
        if case == "cache":
            for name, value in [("west", "CEDAR-321"), ("east", "BIRCH-754"), ("north", "PINE-205")]:
                (project / f"{name}.py").write_text(f"ACTIVE = '{value}'\n")
        for args in [['init','-q'],['add','.'],['-c','user.name=Trial','-c','user.email=trial@example.org','-c','commit.gpgsign=false','-c','core.hooksPath=','commit','-qm','base']]:
            subprocess.run(['git',*args],cwd=project,check=True)
        reason=phase('first',project,out)
        if case=='changed' and reason=='interrupted':
            (project/'requirements.txt').write_text('click==8.2.0\n')
        if case in ('restart','changed','deny') and reason in ['interrupted','normal']:
            phase('resume',project,out)
