"""What makes a media server find a film: its own watching switched on, or being told of one folder; over a folder that passes events on and over a network drive that does not."""
import os,re,sys,pathlib
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import lab
from lab import *
KIND=sys.argv[1]; HERE=pathlib.Path('/srv/here'); SERVED=pathlib.Path('/srv/served'); WAIT=420
if KIND=='jellyfin-12': lab.JF='docker.io/jellyfin/jellyfin:12.4'
def up(name,image,port,*env):
    sh('docker','run','-d','--name',name,'--network',NET,'-v',f'{HERE}:/here','-v','/mnt/served:/drive','-p',f'127.0.0.1::{port}',image); return at(name,port)
lab.up=up
T='Nosferatu (1922)'; ON={'EnableRealtimeMonitor':True}; OFF={}
def source(host,n):
    d=host/'downloads'; d.mkdir(exist_ok=True); sh('ffmpeg','-loglevel','error','-y','-f','lavfi','-i','testsrc=duration=5:size=320x180:rate=5','-c:v','libx264','-preset','ultrafast',str(d/f'{n}.mkv'))
def elsewhere(root,script): sh('docker','run','--rm','-v','/srv/here:/here','-v','/mnt/served:/drive','alpine:3.22','sh','-ec',f'cd /{root}; {script}')
def linked(host,root,d,n): elsewhere(root,f'mkdir "{d}/{T}"; ln "downloads/{n}.mkv" "{d}/{T}/{T}.mkv"; touch -d "2024-01-01 00:00:00" "{d}/{T}"')
def renamed(host,root,d,n): elsewhere(root,f'mkdir "{d}/{T}"; mv "downloads/{n}.mkv" "{d}/{T}/{T}.mkv"')
def copied(host,root,d,n): elsewhere(root,f'mkdir "{d}/{T}"; cp "downloads/{n}.mkv" "{d}/{T}/{T}.mkv"')
def renamed_within(host,root,d,n): elsewhere(root,f'mv "{d}/Old name (1921)" "{d}/{T}"')
def on_the_server(host,root,d,n): f=host/d/T; f.mkdir(); os.link(host/'downloads'/f'{n}.mkv',f/f'{T}.mkv')
CASES={}
def case(name,host,root,options,put,tell=False): CASES[name]=(host,root,f'c{len(CASES)}',options,put,tell)
case('ordinary folder, watching on, hard link from another container',HERE,'here',ON,linked)
case('ordinary folder, watching off, hard link from another container',HERE,'here',OFF,linked)
case('network drive, watching on, hard link from another container',SERVED,'drive',ON,linked)
case('network drive, watching on, rename from another container',SERVED,'drive',ON,renamed)
case('network drive, watching on, copy from another container',SERVED,'drive',ON,copied)
case('network drive, watching on, a folder renamed within the library',SERVED,'drive',ON,renamed_within)
case('network drive, watching off, hard link from another container',SERVED,'drive',OFF,linked)
case('network drive, watching on, put there on the server itself',SERVED,'drive',ON,on_the_server)
case('network drive, watching off, put there on the server itself',SERVED,'drive',OFF,on_the_server)
case('network drive, watching off, on the server itself, told of the folder',SERVED,'drive',OFF,on_the_server,True)
case('network drive, watching off, hard link, told of the folder',SERVED,'drive',OFF,linked,True)
for host,_,d,_,put,_ in CASES.values():
    (host/d).mkdir(parents=True); (host/d).chmod(0o777); source(host,d)
    if put is renamed_within: (host/d/'Old name (1921)').mkdir(); os.link(host/'downloads'/f'{d}.mkv',host/d/'Old name (1921)'/'Old name (1921).mkv')
sh('chmod','-R','a+rwX',str(HERE),str(SERVED))
gone(); sh('docker','network','create',NET); m=media('emby' if KIND=='emby' else 'jellyfin'); print(KIND,call(m['base'],'GET','/System/Info/Public')[1].get('Version')); print(sh('findmnt','-n','/mnt/served'))
for i,(n,(_,root,d,options,*_)) in enumerate(CASES.items()): print('library',n,call(m['base'],'POST',f'/Library/VirtualFolders?name=L{i}&collectionType=movies&paths=%2F{root}%2F{d}&refreshLibrary=true',{'LibraryOptions':options},Authorization=m['auth'])[0])
kept={tuple(v.get('Locations')):v.get('LibraryOptions') or {} for v in call(m['base'],'GET','/Library/VirtualFolders',Authorization=m['auth'])[1]}; on,off=kept[('/here/c0',)],kept[('/here/c1',)]; print('differing between watching on and as we make it:',{k:(on.get(k),off.get(k)) for k in sorted(set(on)|set(off)) if on.get(k)!=off.get(k) and k!='PathInfos'})
print('read back',[(v.get('Locations'),(v.get('LibraryOptions') or {}).get('EnableRealtimeMonitor')) for v in call(m['base'],'GET','/Library/VirtualFolders',Authorization=m['auth'])[1]])
def paths():
    r=call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Movie,Video&Fields=Path&api_key='+m['key'])[1]
    return [i.get('Path','') for i in r.get('Items',[])] if isinstance(r,dict) else []
time.sleep(60); print('before',paths()); found={}; at0={}
for n,(host,root,d,_,put,tell) in CASES.items():
    put(host,root,d,d); at0[n]=time.time()
    if tell: print('told',n,call(m['base'],'POST','/Library/Media/Updated',{'Updates':[{'Path':f'/{root}/{d}/{T}','UpdateType':'Created'}]},Authorization=m['auth'])[0])
t0=time.time()
while time.time()-t0<WAIT and len(found)<len(CASES):
    p=paths()
    for n,(_,root,d,*_) in CASES.items():
        if n not in found and any(x.startswith(f'/{root}/{d}/{T}') for x in p): found[n]=time.time()-at0[n]; print('  %4.0f s'%found[n],n,flush=True)
    time.sleep(3)
print('===',KIND,'in %d s'%WAIT)
for n in CASES: print('  ',n+':','found after %.0f s'%found[n] if n in found else 'NOT FOUND')
print('asked to look at everything',call(m['base'],'POST','/Library/Refresh',Authorization=m['auth'])[0]); t0=time.time()
while time.time()-t0<120 and sum(T in x for x in paths())<len(CASES): time.sleep(2)
print(re.sub(r'\x1b\[[0-9;]*m','','\n'.join([l for l in sh('docker','logs',m['host'],ok=False).splitlines() if re.search('atching dir|will be refreshed|onitor|inotify',l)][-40:]))); print('=== after that %d of %d in %.0f s'%(sum(T in x for x in paths()),len(CASES),time.time()-t0)); gone()
