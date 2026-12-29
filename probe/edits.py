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
for r in('still','plain'): show(r,'Game of Thrones','Season 01',[1],('Game of Thrones',1399)); 
m=media('jellyfin'); print('JELLYFIN',call(m['base'],'GET','/System/Info/Public')[1].get('Version'))
for r,saves in(('still',True),('plain',False)): print('library',r,call(m['base'],'POST',f'/Library/VirtualFolders?name={r}&collectionType=tvshows&paths=%2Fdata%2F{r}&refreshLibrary=true',{'LibraryOptions':{'EnableRealtimeMonitor':False,'SaveLocalMetadata':saves,'MetadataSavers':['Nfo'] if saves else []}},Authorization=m['auth'])[0])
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
LIGHT='?Recursive=false&MetadataRefreshMode=None&ImageRefreshMode=None&ReplaceAllMetadata=false&ReplaceAllImages=false'
WAYS={'Lost':LIGHT,'Succession':None}; ROOT={'Chernobyl':'plain'}
for n in WAYS: show(ROOT.get(n,'still'),n,'Season 01',[1,2])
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
def episodes(i): return {x['Name']:shown(x['Id']) for x in call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Episode&Fields=Path',Authorization=m['auth'])[1].get('Items',[]) if x.get('SeriesId')==i}
def whole(i): return dict(series=shown(i),episodes=episodes(i))
def files(n): return {str(f.relative_to(DATA/ROOT.get(n,'still')/n)):(hashlib.sha256(f.read_bytes()).hexdigest()[:10],f.stat().st_mtime_ns) for f in sorted((DATA/ROOT.get(n,'still')/n).rglob('*')) if f.is_file()}
ids={pathlib.Path(x['Path']).name:x['Id'] for x in call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Series&Fields=Path',Authorization=m['auth'])[1].get('Items',[])}; print('ids',len(ids))
for n in WAYS:
    i=ids[n]; x=item(i); x.update(Name=f'My own {n}',Overview='Written by hand',Genres=['Chosen'],GenreItems=[{'Name':'Chosen'}],Tags=['ours'],LockedFields=['Overview'])
    print('change',n,call(m['base'],'POST',f'/Items/{i}',x,Authorization=m['auth'])[0],'picture',raw('POST',f'/Items/{i}/Images/Primary',base64.b64encode(png(200,30,90)),'image/png')[0])
for n in WAYS:
    for x in [x for x in call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Episode',Authorization=m['auth'])[1].get('Items',[]) if x.get('SeriesId')==ids[n]][:1]:
        e=item(x['Id']); e.update(Name=f'My own episode of {n}',Overview='An episode by hand',LockedFields=['Name']); print('change episode',n,call(m['base'],'POST',f"/Items/{x['Id']}",e,Authorization=m['auth'])[0])
time.sleep(10); idle(); sh('sudo','chmod','-R','a+rwX',str(DATA)); own={n:DATA/'still'/n/'Season 01'/'season.nfo' for n in WAYS}
for f in own.values(): f.write_text(f.read_text().replace('<season>','<season>\n  <mine>kept</mine>',1).replace('<plot />','<plot>Written by the owner</plot>').replace('<plot></plot>','<plot>Written by the owner</plot>').replace('<title>','<title>My own '))
MINE={n:f.read_text() for n,f in own.items()}; print('OWN',repr(MINE['Lost']))
time.sleep(1); sh('sudo','chmod','-R','a+rwX',str(DATA)); WAS={n:whole(ids[n]) for n in WAYS}; ON={n:files(n) for n in WAYS}
print('WAS',WAS['Lost']); print('FILES',list(ON['Lost']))
def has(i): return tuple(len(call(m['base'],'GET',f'/Shows/{i}/{k}',Authorization=m['auth'])[1].get('Items',[])) for k in('Seasons','Episodes'))
def compared(n,label,ask):
    i=ids[n]; before=has(i); r=ask(); t=time.time()
    while time.time()-t<60 and has(i)!=(1,2): time.sleep(1)
    took=time.time()-t; time.sleep(30); idle(); sh('sudo','chmod','-R','a+rX',str(DATA)); now=whole(i); on=files(n)
    new=[f for f in on if f not in ON[n]]; gone=[f for f in ON[n] if f not in on]; other=[f for f in on if f in ON[n] and on[f][0]!=ON[n][f][0]]; touched=[f for f in on if f in ON[n] and on[f][0]==ON[n][f][0] and on[f][1]!=ON[n][f][1]]
    print('ASKED',n,label,r,'| season, episodes',before,'->',has(i),'after %.0f s'%took,'| SERIES','kept' if now['series']==WAS[n]['series'] else 'CHANGED '+str((WAS[n]['series'],now['series'])),'| EPISODES','kept' if now['episodes']==WAS[n]['episodes'] else 'CHANGED '+str((WAS[n]['episodes'],now['episodes'])),'| FILES','kept' if on==ON[n] else f'new {new} gone {gone} changed {other} written again {touched}',flush=True)
for n,way in WAYS.items():
    if way: compared(n,'light',lambda: call(m['base'],'POST',f'/Items/{ids[n]}/Refresh{way}',Authorization=m['auth'])[0])
compared('Succession','a whole look, nothing else',look)
for n,f in own.items():
    t=f.read_text(); print('AFTERWARDS',n,'| the whole file','the same' if t==MINE[n] else 'other','| title by hand','kept' if '<title>My own Season 1</title>' in t else 'LOST','| added element','kept' if '<mine>kept</mine>' in t else 'LOST','| shown as',[x.get('Name') for x in call(m['base'],'GET',f'/Shows/{ids[n]}/Seasons',Authorization=m['auth'])[1].get('Items',[])])
    if t!=MINE[n]:
        import difflib; print('\n'.join('DIFF '+l for l in difflib.unified_diff(MINE[n].splitlines(),t.splitlines(),lineterm='',n=0)))
