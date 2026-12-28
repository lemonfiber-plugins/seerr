"""What makes a media server find a film: its own watching switched on, or being told of one folder; over a folder that passes events on and over a network drive that does not."""
import os,sys,pathlib,urllib.parse
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import lab
from lab import *
KIND=sys.argv[1]; HERE=pathlib.Path('/srv/here'); SERVED=pathlib.Path('/srv/served'); WAIT=420
if KIND=='jellyfin-12': lab.JF='docker.io/jellyfin/jellyfin:12.4'
def up(name,image,port,*env):
    sh('docker','run','-d','--name',name,'--network',NET,'-v',f'{HERE}:/here','-v','/mnt/served:/drive','-p',f'127.0.0.1::{port}',image); return at(name,port)
lab.up=up
def film(d,title):
    f=d/title; f.mkdir(parents=True); sh('ffmpeg','-loglevel','error','-y','-f','lavfi','-i','testsrc=duration=5:size=320x180:rate=5','-c:v','libx264','-preset','ultrafast',str(f/f'{title}.mkv')); sh('chmod','-R','a+rwX',str(d))
ON={'EnableRealtimeMonitor':True}
CASES={'ordinary folder, watching on':(HERE,'here','w',ON,False),'network drive, watching on':(SERVED,'drive','w',ON,False),'ordinary folder, as we make it, told of the folder':(HERE,'here','t',{},True),'network drive, as we make it, told of the folder':(SERVED,'drive','t',{},True),'network drive, watching on, told of the folder':(SERVED,'drive','wt',ON,True),'ordinary folder, as we make it, told nothing':(HERE,'here','n',{},False)}
for host,_,d,_,_ in CASES.values(): (host/d).mkdir(parents=True,exist_ok=True); (host/d).chmod(0o777)
gone(); sh('docker','network','create',NET); m=media('emby' if KIND=='emby' else 'jellyfin'); print(KIND,call(m['base'],'GET','/System/Info/Public')[1].get('Version'))
for i,(n,(_,root,d,options,_)) in enumerate(CASES.items()): print('library',n,call(m['base'],'POST',f'/Library/VirtualFolders?name=L{i}&collectionType=movies&paths=%2F{root}%2F{d}&refreshLibrary=true',{'LibraryOptions':options},Authorization=m['auth'])[0])
print('read back',[(v.get('Locations'),(v.get('LibraryOptions') or {}).get('EnableRealtimeMonitor')) for v in call(m['base'],'GET','/Library/VirtualFolders',Authorization=m['auth'])[1]])
def paths():
    r=call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Movie,Video&Fields=Path&api_key='+m['key'])[1]
    return [i.get('Path','') for i in r.get('Items',[])] if isinstance(r,dict) else []
time.sleep(60); t0=time.time(); found={}; T='Nosferatu (1922)'
for n,(host,root,d,_,tell) in CASES.items():
    film(host/d,T)
    if tell: print('told',n,call(m['base'],'POST','/Library/Media/Updated',{'Updates':[{'Path':f'/{root}/{d}/{T}','UpdateType':'Created'}]},Authorization=m['auth']))
while time.time()-t0<WAIT and len(found)<len(CASES):
    p=paths()
    for n,(_,root,d,_,_) in CASES.items():
        if n not in found and any(x.startswith(f'/{root}/{d}/') for x in p): found[n]=time.time()-t0; print('  %4.0f s'%found[n],n,flush=True)
    time.sleep(3)
print('===',KIND,'in %d s'%WAIT)
for n in CASES: print('  ',n+':','found after %.0f s'%found[n] if n in found else 'NOT FOUND')
print('asked to look at everything',call(m['base'],'POST','/Library/Refresh',Authorization=m['auth'])[0]); t0=time.time()
while time.time()-t0<120 and len(paths())<len(CASES): time.sleep(2)
print('=== after that %d of %d in %.0f s'%(len(paths()),len(CASES),time.time()-t0)); gone()
