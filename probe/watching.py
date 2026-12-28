"""Whether a media server finds a film by itself: over a folder that passes events on and over a network drive that does not, in a library made empty and in one made with a film in it."""
import os,sys,pathlib
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import lab
from lab import *
KIND=sys.argv[1]; HERE=pathlib.Path('/srv/here'); SERVED=pathlib.Path('/srv/served'); MOUNTED='/mnt/served'; WAIT=420
def up(name,image,port,*env):
    sh('docker','run','-d','--name',name,'--network',NET,'-v',f'{HERE}:/here','-v',f'{MOUNTED}:/drive','-p',f'127.0.0.1::{port}',image); return at(name,port)
lab.up=up
def film(d,title):
    d.mkdir(parents=True,exist_ok=True); f=d/title; f.mkdir(); sh('ffmpeg','-loglevel','error','-y','-f','lavfi','-i','testsrc=duration=5:size=320x180:rate=5','-c:v','libx264','-preset','ultrafast',str(f/f'{title}.mkv')); sh('chmod','-R','a+rwX',str(d))
CASES={'an ordinary folder, library made empty':(HERE/'empty','/here/empty'),'an ordinary folder, a film in it already':(HERE/'full','/here/full'),'a network drive, library made empty':(SERVED/'empty','/drive/empty'),'a network drive, a film in it already':(SERVED/'full','/drive/full')}
for n,(host,_) in CASES.items():
    host.mkdir(parents=True,exist_ok=True); host.chmod(0o777)
    if 'already' in n: film(host,'Metropolis (1927)')
print(sh('findmnt',MOUNTED,ok=False)); gone(); sh('docker','network','create',NET); m=media(KIND)
def paths():
    r=call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Movie,Video&Fields=Path&api_key='+m['key'])[1]
    return [i.get('Path','') for i in r.get('Items',[])] if isinstance(r,dict) else []
for i,(n,(_,inside)) in enumerate(CASES.items()):
    print('library',n,call(m['base'],'POST',f'/Library/VirtualFolders?name=L{i}&collectionType=movies&paths={inside.replace("/","%2F")}&refreshLibrary=true',{'LibraryOptions':{}},Authorization=m['auth'])[0])
for _ in range(60):
    if sum('/full/' in p for p in paths())>=2: break
    time.sleep(2)
print('at the start',paths()); print('watching',[(v.get('Name'),v.get('Locations'),(v.get('LibraryOptions') or {}).get('EnableRealtimeMonitor')) for v in call(m['base'],'GET','/Library/VirtualFolders',Authorization=m['auth'])[1]])
time.sleep(30); t0=time.time(); found={}
for n,(host,_) in CASES.items(): film(host,'Nosferatu (1922)')
while time.time()-t0<WAIT and len(found)<4:
    p=paths()
    for n,(_,inside) in CASES.items():
        if n not in found and any(x.startswith(inside) and 'Nosferatu' in x for x in p): found[n]=time.time()-t0; print('  %4.0f s'%found[n],n,flush=True)
    time.sleep(3)
print('===',KIND,'WITHOUT BEING ASKED, in %d s'%WAIT)
for n in CASES: print('  ',n+':','found after %.0f s'%found[n] if n in found else 'NOT FOUND')
print('asked to look',call(m['base'],'POST','/Library/Refresh',Authorization=m['auth'])[0]); t0=time.time()
while time.time()-t0<120 and sum('Nosferatu' in x for x in paths())<4: time.sleep(2)
print('=== after being asked: %d of 4 in %.0f s'%(sum('Nosferatu' in x for x in paths()),time.time()-t0)); gone()
