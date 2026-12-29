"""What reading one series again leaves of what somebody changed by hand, and of the files beside it, with the saving of nfo files and pictures switched on."""
import os,sys,pathlib
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import lab
DATA=pathlib.Path('/tmp/seasons'); lab.JF=sys.argv[1]
def up(name,image,port,*env):
    lab.sh('docker','rm','-fv',name,ok=False); lab.sh('docker','run','-d','--name',name,'--network',lab.NET,'-v',f'{DATA}:/data','-p',f'127.0.0.1::{port}',image); return lab.at(name,port)
lab.up=up
from lab import *
SRC='/tmp/one.mkv'; sh('ffmpeg','-loglevel','error','-y','-f','lavfi','-i','testsrc=duration=150:size=640x360:rate=5','-c:v','libx264','-preset','ultrafast',SRC)
def show(root,name,season,eps,nfo=None):
    d=DATA/root/name/season; d.mkdir(parents=True,exist_ok=True)
    if nfo: (DATA/root/name/'tvshow.nfo').write_text(f'<tvshow><title>{nfo[0]}</title><tmdbid>{nfo[1]}</tmdbid><uniqueid type="tmdb" default="true">{nfo[1]}</uniqueid></tvshow>')
    for e in eps: sh('cp',SRC,str(d/f'{name} S01E0{e}.mkv'))
    sh('sudo','chmod','-R','a+rwX',str(DATA))
sh('docker','network','create',NET,ok=False)
for r in('still',): show(r,'Game of Thrones','Season 01',[1],('Game of Thrones',1399)); 
m=media('jellyfin'); print('JELLYFIN',call(m['base'],'GET','/System/Info/Public')[1].get('Version'))
for r,on in(('still',False),): print('library',r,call(m['base'],'POST',f'/Library/VirtualFolders?name={r}&collectionType=tvshows&paths=%2Fdata%2F{r}&refreshLibrary=true',{'LibraryOptions':{'EnableRealtimeMonitor':on,'SaveLocalMetadata':True,'MetadataSavers':['Nfo']}},Authorization=m['auth'])[0])
def held(when):
    for s in sorted(call(m['base'],'GET',f'/Items?Recursive=true&IncludeItemTypes=Series&Fields=Path',Authorization=m['auth'])[1].get('Items',[]),key=lambda s:s.get('Path') or ''):
        se=call(m['base'],'GET',f'/Shows/{s["Id"]}/Seasons',Authorization=m['auth'])[1].get('Items',[]); ep=call(m['base'],'GET',f'/Items?Recursive=true&IncludeItemTypes=Episode&ParentId={s["Id"]}',Authorization=m['auth'])[1].get('Items',[])
        print(f'{when:34}',s.get('Path'),'SEASONS',[(x['Name'],x.get('IndexNumber'),x.get('LocationType')) for x in se],'EPISODES',[(x.get('ParentIndexNumber'),x.get('IndexNumber'),bool(x.get('SeasonId'))) for x in ep],flush=True)

def look(): return call(m['base'],'POST','/Library/Refresh',Authorization=m['auth'])[0]
def idle():
    for _ in range(90):
        if all(t['State']=='Idle' for t in call(m['base'],'GET','/ScheduledTasks',Authorization=m['auth'])[1] if t.get('Key')=='RefreshLibrary'): return
        time.sleep(1)
time.sleep(5); idle(); time.sleep(5); held('made')
print('SCHEDULE',[(t['Name'],t['Triggers']) for t in call(m['base'],'GET','/ScheduledTasks',Authorization=m['auth'])[1] if t.get('Key')=='RefreshLibrary'])
import base64,hashlib,struct,zlib
F='&ReplaceAllMetadata=false&ReplaceAllImages=false'
WAYS={'Chernobyl':'','Severance':'?Recursive=true','Andor':'?Recursive=true&MetadataRefreshMode=FullRefresh&ImageRefreshMode=Default'+F,'Fargo':'?Recursive=false&MetadataRefreshMode=None&ImageRefreshMode=None'+F,'Lost':'?Recursive=true&MetadataRefreshMode=None&ImageRefreshMode=None'+F,'Succession':'?Recursive=true&MetadataRefreshMode=ValidationOnly&ImageRefreshMode=ValidationOnly'+F}
for n in WAYS: show('still',n,'Season 01',[1,2])
print('look',look()); time.sleep(3); idle(); time.sleep(15)
def png(r,g,b):
    raw=b''.join(b'\0'+bytes((r,g,b))*60 for _ in range(90)); c=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d)); return b'\x89PNG\r\n\x1a\n'+c(b'IHDR',struct.pack('>IIBBBBB',60,90,8,2,0,0,0))+c(b'IDAT',zlib.compress(raw))+c(b'IEND',b'')
def raw(method,path,data=None,kind=None):
    q=urllib.request.Request(m['base']+path,data=data,method=method,headers={'Authorization':m['auth'],**({'Content-Type':kind} if kind else {})})
    try:
        with urllib.request.urlopen(q,timeout=30) as r: return r.status,r.read()
    except urllib.error.HTTPError as e: return e.code,e.read()[:200]
USER=call(m['base'],'GET','/Users/Me',Authorization=m['auth'])[1]['Id']
def item(i): return call(m['base'],'GET',f'/Items/{i}?userId={USER}',Authorization=m['auth'])[1]
def shown(i): x=item(i); return dict(name=x.get('Name'),overview=(x.get('Overview') or '')[:40],genres=x.get('Genres'),locked=x.get('LockedFields'),lock=x.get('LockData'),tags=x.get('Tags'),studios=[y['Name'] for y in x.get('Studios') or []],rating=x.get('OfficialRating'),ids=x.get('ProviderIds'),picture=hashlib.sha256(raw('GET',f'/Items/{i}/Images/Primary')[1]).hexdigest()[:12],backdrops=len(x.get('BackdropImageTags') or []))
def files(n): return {str(f.relative_to(DATA/'still'/n)):(hashlib.sha256(f.read_bytes()).hexdigest()[:10],f.stat().st_mtime_ns) for f in sorted((DATA/'still'/n).rglob('*')) if f.is_file()}
ids={pathlib.Path(x['Path']).name:x['Id'] for x in call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Series&Fields=Path',Authorization=m['auth'])[1].get('Items',[])}; print('ids',len(ids))
for n in WAYS:
    i=ids[n]; x=item(i); x.update(Name=f'My own {n}',Overview='Written by hand',Genres=['Chosen'],GenreItems=[{'Name':'Chosen'}],Tags=['ours'],LockedFields=['Overview'])
    print('change',n,call(m['base'],'POST',f'/Items/{i}',x,Authorization=m['auth'])[0],'picture',raw('POST',f'/Items/{i}/Images/Primary',base64.b64encode(png(200,30,90)),'image/png')[0])
time.sleep(10); idle(); sh('sudo','chmod','-R','a+rwX',str(DATA)); WAS={n:shown(ids[n]) for n in WAYS}; ON={n:files(n) for n in WAYS}
print('WAS',WAS['Chernobyl']); print('FILES',list(ON['Chernobyl']))
def has(i): return tuple(len(call(m['base'],'GET',f'/Shows/{i}/{k}',Authorization=m['auth'])[1].get('Items',[])) for k in('Seasons','Episodes'))
for n,way in WAYS.items():
    i=ids[n]; before=has(i); r=call(m['base'],'POST',f'/Items/{i}/Refresh{way}',Authorization=m['auth'])[0]; t=time.time()
    while time.time()-t<40 and has(i)!=(1,2): time.sleep(1)
    took=time.time()-t; time.sleep(30); sh('sudo','chmod','-R','a+rX',str(DATA)); now=shown(i); on=files(n); gone=[f for f in ON[n] if f not in on]; new=[f for f in on if f not in ON[n]]; other=[f for f in on if f in ON[n] and on[f][0]!=ON[n][f][0]]; touched=[f for f in on if f in ON[n] and on[f][0]==ON[n][f][0] and on[f][1]!=ON[n][f][1]]
    print('ASKED',n,way or '(nothing said)',r,'| season, episodes',before,'->',has(i),'after %.0f s'%took,'| DETAILS','kept' if now==WAS[n] else 'CHANGED '+str({k:(WAS[n][k],now[k]) for k in now if now[k]!=WAS[n][k]}),'| FILES','kept' if on==ON[n] else f'new {new} gone {gone} changed {other} written again {touched}',flush=True)
quiet={n:(shown(ids[n]),files(n)) for n in WAYS}; print('look',look()); time.sleep(3); idle(); time.sleep(20); sh('sudo','chmod','-R','a+rX',str(DATA))
for n in WAYS: print('A WHOLE LOOK, for comparison',n,'details','kept' if shown(ids[n])==quiet[n][0] else 'changed','files',[f for f in files(n) if files(n)[f]!=quiet[n][1].get(f)])
print('NAMING',[(x.get('SeriesName'),bool(x.get('SeriesId'))) for x in call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Episode&SortBy=DateCreated&SortOrder=Descending&Limit=4',Authorization=m['auth'])[1].get('Items',[])])
