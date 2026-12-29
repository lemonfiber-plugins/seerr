import os,pathlib,sys
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from lab import *
BAD=[]; CONF=pathlib.Path('/tmp/adapter'); AK='probe-adapter-key'; AT='http://127.0.0.1:18080'
def held(what,ok,why=''):
    print(('HELD  ' if ok else 'BROKEN'),what,'' if ok else why,flush=True)
    if not ok: BAD.append(what)
def adapter(base):
    CONF.mkdir(exist_ok=True); (CONF/'lemonfiber.key').write_text(AK); (CONF/'upstream.json').write_text(json.dumps({'api_key':KEY}))
    p=subprocess.Popen(['target/release/seerr-adapter','--listen','127.0.0.1:18080','--upstream',base.removesuffix('/api/v1'),'--configuration',str(CONF)])
    for _ in range(60):
        if call(AT,'GET','/lemonfiber/adapter/v1/about',Authorization=f'Bearer {AK}')[0]==200: break
        time.sleep(.5)
    return p
def ask(op,**body): return call(AT,'POST',f'/lemonfiber/request.intake/v1/{op}',body,Authorization=f'Bearer {AK}')
def source(m,**cred): return dict(at=f'http://{m["host"]}:8096',protocol=m['kind'],credential=cred,members_sign_in=True)
def owned(m): return source(m,**{'user-pass':dict(username='operator',password=PW)})
def also(m,name,pw):
    u=call(m['base'],'POST','/Users/New',{'Name':name,'Password':pw},Authorization=m['auth'])[1]
    if m['kind']=='emby': call(m['base'],'POST',f'/Users/{u["Id"]}/Password',{'NewPw':pw},Authorization=m['auth'])
    return u['Id']
def every(b): return {u['id']:u for u in S(b,'GET','/user?take=50')[1]['results']}
def main_of(b,i): return S(b,'GET',f'/user/{i}/settings/main')[1]
def link(m): return ask('link_media_server',at=dict(host=m['host'],port=8096,base=''),key=m['key'])
def fresh(kind):
    gone(); sh('docker','network','create',NET); return media(kind)
def set_up(b,m):
    r=ask('establish',source=owned(m)); held(f'the owner signs in through {m["kind"]}',r[0] in(200,204),str(r))
    r=ask('configure_identity',source=source(m,**{'api-key':m['key']})); held('setup is finished with a key',r[0] in(200,204),str(r))
    p=S(b,'GET','/settings/public')[1]; held('Seerr is set up on it',p['initialized'] and p['mediaServerType']=={'jellyfin':2,'emby':3}[m['kind']],str(p.get('mediaServerType')))
print('=== ROUTE 1: Emby from the start')
e=fresh('emby'); b=seerr(); a=adapter(b); set_up(b,e)
held('ana is linked',ask('link_members',members=[e['ana']])[0] in(200,204)); held('and found',ask('member_for',media_server_id=e['ana'])[1]=='2')
o=member(b,'ana',EPW); held('ana asks for a film herself',asks(b,o,603)[0]==201); a.terminate(); a.wait()
print('=== ROUTE 2: Jellyfin first, then Emby')
j=fresh('jellyfin'); e=media('emby'); ids={}
for n in('ben','cas'): ids[n]=(also(j,n,APW),also(e,n,EPW))
b=seerr(); a=adapter(b); set_up(b,j)
held('three are linked on Jellyfin',ask('link_members',members=[j['ana'],ids['ben'][0],ids['cas'][0]])[0] in(200,204))
before={u['jellyfinUsername']:i for i,u in every(b).items()}; ana,ben,cas=(before[n] for n in('ana','ben','cas'))
S(b,'POST',f'/user/{ana}/settings/main',{**main_of(b,ana),'movieQuotaLimit':2,'movieQuotaDays':7,'tvQuotaLimit':1,'tvQuotaDays':30})
S(b,'POST',f'/user/{ben}/settings/permissions',{'permissions':32|128})
S(b,'POST',f'/user/{cas}/settings/permissions',{'permissions':0}); S(b,'POST',f'/user/{cas}/settings/password',{'newPassword':'cas-own-seerr-pw'})
o=member(b,'ana',APW); held('she asks for two films and two seasons',[asks(b,o,603)[0],asks(b,o,604)[0],call(b,'POST','/request',{'mediaType':'tv','mediaId':1399,'seasons':[1,2]},opener=o)[0]]==[201,201,403],'')
S(b,'POST',f'/user/{ana}/settings/main',{**main_of(b,ana),'tvQuotaLimit':2}); held('two seasons',call(b,'POST','/request',{'mediaType':'tv','mediaId':1399,'seasons':[1,2]},opener=o)[0]==201)
S(b,'POST','/request/1/approve'); held('one film is approved',S(b,'GET','/request/1')[1]['status']==2)
owner=every(b)[1]['jellyfinUserId']
r=ask('establish',source=owned(e)); held('before Seerr is pointed there the owner is not moved, and it says so',r[0]>=400 and 'reaches another media server' in str(r[1]),str(r)); held('and nothing changed',every(b)[1]['jellyfinUserId']==owner)
held('Seerr is pointed at Emby',link(e)[0] in(200,204)); r=ask('establish',source=owned(e)); held('the owner signs in there again',r[0] in(200,204),str(r))
u=every(b); s=S(b,'GET','/settings/jellyfin')[1]
held('as the same account',u[1]['jellyfinUserId']==e['op'] and u[1]['userType']==4 and u[1]['email']=='admin@lemonfiber.local',str(u[1])); held('and Seerr still reaches Emby',s['ip']==e['host'] and s['apiKey']==e['key'],s['ip'])
held('a second time changes nothing',ask('establish',source=owned(e))[0] in(200,204) and every(b)[1]['jellyfinUserId']==e['op'])
r=ask('link_members',members=[e['ana'],ids['ben'][1],ids['cas'][1]]); held('the three are linked on Emby',r[0] in(200,204),str(r))
u=every(b); now={x['jellyfinUsername']:i for i,x in u.items() if x['userType']==4}; na,nb,nc=(now[n] for n in('ana','ben','cas')); users(b); reqs(b)
m=main_of(b,na); held('LIMITS: hers came along',(m['movieQuotaLimit'],m['movieQuotaDays'],m['tvQuotaLimit'],m['tvQuotaDays'])==(2,7,2,30),str(m))
held('what each may ask for came along',(u[na]['permissions'],u[nb]['permissions'],u[nc]['permissions'])==(32,160,0),str([u[i]['permissions'] for i in(na,nb,nc)]))
q={x['id']:x for x in S(b,'GET','/request?take=50')[1]['results']}; held('what waits is hers, the approved one stays',(q[1]['requestedBy']['id'],q[2]['requestedBy']['id'],q[3]['requestedBy']['id'])==(ana,na,na),str({i:x['requestedBy']['id'] for i,x in q.items()}))
held('the seasons are as she asked them',sorted(x['seasonNumber'] for x in q[3]['seasons'])==[1,2] and q[3]['status']==1)
held('CLOSED: the old accounts ask for nothing',[u[i]['permissions'] for i in(ana,ben,cas)]==[0,0,0]); held('and are told apart',[u[i]['email'] for i in(ana,ben,cas)]==[f'left-{i}@lemonfiber.invalid' for i in(ana,ben,cas)],str([u[i]['email'] for i in(ana,ben,cas)]))
held('her old browser asks for nothing',asks(b,o,605)[0]==403)
S(b,'POST','/settings/main',{'localLogin':True}); r=call(b,'POST','/auth/local',{'email':f'left-{cas}@lemonfiber.invalid','password':'cas-own-seerr-pw'}); held('an old password of Seerr\'s own opens nothing',r[0]==403,str(r[0]))
held('and none of Jellyfin does',call(b,'POST','/auth/jellyfin',{'username':'ana','password':APW})[0]>=400)
n=member(b,'ana',EPW); held('ana signs in with Emby, as her new account',call(b,'GET','/auth/me',opener=n)[1].get('id')==na); held('and her limit holds',asks(b,n,606)[0]==201 and asks(b,n,607)[0]==403)
c=len(every(b)); held('linking them again makes nobody twice',ask('link_members',members=[e['ana'],ids['ben'][1],ids['cas'][1]])[0] in(200,204) and len(every(b))==c)
print('=== AND BACK to Jellyfin')
held('pointed back',link(j)[0] in(200,204)); r=ask('establish',source=owned(j)); held('the owner is back',r[0] in(200,204) and every(b)[1]['jellyfinUserId']==j['op'],str(r))
r=ask('link_members',members=[j['ana'],ids['ben'][0],ids['cas'][0]]); u=every(b); users(b); reqs(b); held('ana has her first account again',r[0] in(200,204) and u[ana]['email']=='ana' and u[ana]['permissions']==32,str((r,u[ana])))
m=main_of(b,ana); held('with her limits',(m['movieQuotaLimit'],m['tvQuotaLimit'])==(2,2),str(m)); held('ben approves his own',u[ben]['permissions']==160)
q={x['id']:x['requestedBy']['id'] for x in S(b,'GET','/request?take=50')[1]['results']}; held('and what she asked for',q[1]==ana and q[2]==ana and q[3]==ana,str(q)); held('nobody is there twice',len(u)==c)
o=member(b,'ana',APW); held('she signs in through Jellyfin',call(b,'GET','/auth/me',opener=o)[1].get('id')==ana); a.terminate()
logs(40); print('BROKEN:',BAD); sys.exit(1 if BAD else 0)
