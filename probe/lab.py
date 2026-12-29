import json,subprocess,sys,time,urllib.request,urllib.error,http.cookiejar
EMBY='docker.io/emby/embyserver@sha256:71bbeb6916beea15ccd81c4ea85de0b5e83bce3ee8584dc66a313aef16df3a09'
import os
JF=os.environ.get('JF_IMAGE') or 'docker.io/jellyfin/jellyfin@sha256:aefb67e6a7ff1debdd154a78a7bbb780fd0c873d8639210a7f6a2016ad2b35db'
SEERR='ghcr.io/seerr-team/seerr@sha256:aadee014b40e28cf9aa4928bc9d1183a6eb08f8c44d543cddc9efdcb16549be2'
NET='msvc-lab'; KEY='lab-key-0123456789abcdef'; PW='lab-owner-pw-1'; APW='lab-ana-pw-1'; EPW='lab-ana-pw-2'
MB='MediaBrowser Client="lab", Device="lab", DeviceId="lab", Version="1.0"'
def sh(*a,ok=True):
    r=subprocess.run(a,capture_output=True,text=True)
    if ok and r.returncode: raise SystemExit(f'{a}: {r.stderr}')
    return r.stdout.strip()
def gone():
    for n in ('msvc-emby','msvc-jf','msvc-seerr'): sh('docker','rm','-fv',n,ok=False)
    sh('docker','network','rm',NET,ok=False)
def up(name,image,port,*env):
    sh('docker','run','-d','--pull','never','--name',name,'--network',NET,'--memory','1500m',*[x for e in env for x in ('-e',e)],'-p',f'127.0.0.1::{port}',image)
    return at(name,port)
def at(name,port): return 'http://'+sh('docker','port',name,str(port)).splitlines()[0]
def call(base,method,path,body=None,opener=None,timeout=60,**h):
    d=None if body is None else json.dumps(body).encode()
    q=urllib.request.Request(base+path,data=d,method=method,headers={k.replace('_','-'):v for k,v in h.items()})
    if d is not None: q.add_header('Content-Type','application/json')
    elif method=='POST': q.data=b''
    try:
        with (opener.open if opener else urllib.request.urlopen)(q,timeout=timeout) as r: s,t=r.status,r.read().decode('utf8','replace')
    except urllib.error.HTTPError as e: s,t=e.code,e.read().decode('utf8','replace')
    except Exception as e: return 0,str(e)
    try: return s,json.loads(t)
    except ValueError: return s,t
def wait(base,path,n=120):
    began=time.time()
    for _ in range(n):
        asked=time.time(); s,_b=call(base,'GET',path,timeout=60)
        if 200<=s<500 and s!=404: print('ANSWERED',path,s,'after %.1f s, the call itself %.1f s'%(time.time()-began,time.time()-asked),flush=True); return
        time.sleep(1)
    raise SystemExit(f'{base}{path} never answered')
def ready(b):
    for _ in range(150):
        s,t=call(b,'GET','/Startup/User',timeout=5)
        if s==200 and isinstance(t,dict): return
        time.sleep(1)
    raise SystemExit('the wizard never answered')
def media(kind):
    name,image=(('msvc-emby',EMBY) if kind=='emby' else ('msvc-jf',JF))
    b=up(name,image,8096); ready(b)
    print(kind,'first user',call(b,'GET','/Startup/User')[0],call(b,'POST','/Startup/User',{'Name':'operator','Password':PW})[0],call(b,'POST','/Startup/Complete')[0])
    s,a=call(b,'POST','/Users/AuthenticateByName',{'Username':'operator','Pw':PW},Authorization=MB); assert s==200,(s,a)
    auth=MB+f', Token="{a["AccessToken"]}"'
    pw=APW if kind=='jellyfin' else EPW
    s,u=call(b,'POST','/Users/New',{'Name':'ana','Password':pw},Authorization=auth); assert s<300,(s,u)
    if kind=='emby': print('emby ana password',call(b,'POST',f'/Users/{u["Id"]}/Password',{'NewPw':pw},Authorization=auth)[0])
    call(b,'POST','/Auth/Keys?App=lemonfiber',Authorization=auth)
    k=[x for x in call(b,'GET','/Auth/Keys',Authorization=auth)[1]['Items'] if x['AppName']=='lemonfiber'][0]['AccessToken']
    return dict(base=b,host=name,key=k,ana=u['Id'],op=a['User']['Id'],pw=pw,auth=auth,kind=kind)
def seerr():
    b=up('msvc-seerr',SEERR,5055,f'API_KEY={KEY}','LOG_LEVEL=debug'); wait(b,'/api/v1/status'); return b+'/api/v1'
def S(b,m,p,body=None,**h): return call(b,m,p,body,X_Api_Key=KEY,**h)
def owner(b,m,kind):
    r=S(b,'POST','/auth/jellyfin',{'username':'operator','password':PW,'hostname':m['host'],'port':8096,'useSsl':False,'urlBase':'','email':'admin@lemonfiber.local','serverType':kind}); print('owner signs in, type',kind,r[0],short(r[1])); return r
def linked(b,m):
    r=S(b,'POST','/settings/jellyfin',{'ip':m['host'],'port':8096,'useSsl':False,'urlBase':'','apiKey':m['key']}); print('link',r[0],short(r[1])); return r
def short(x):
    if isinstance(x,dict): x={k:v for k,v in x.items() if k in('id','email','jellyfinUserId','jellyfinUsername','userType','message','error','permissions','name','serverId','requestCount','displayName','status','code')}
    return json.dumps(x)[:420]
def member(b,name,pw):
    o=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    r=call(b,'POST','/auth/jellyfin',{'username':name,'password':pw},opener=o); print('member',name,'signs in',r[0],short(r[1])); return o
def asks(b,o,movie):
    r=call(b,'POST','/request',{'mediaType':'movie','mediaId':movie},opener=o); print('asks for',movie,r[0],short(r[1])); return r
def users(b):
    for u in S(b,'GET','/user?take=50')[1]['results']: print('   user',{k:u.get(k) for k in('id','email','jellyfinUsername','jellyfinUserId','userType','requestCount','permissions')})
def reqs(b):
    for r in S(b,'GET','/request?take=50')[1]['results']: print('   request',r['id'],'tmdb',r['media']['tmdbId'],'by',r['requestedBy']['id'],r['requestedBy'].get('email'),'status',r['status'])
def finish(b): print('finish',S(b,'POST','/settings/main',{'mediaServerLogin':True})[0],S(b,'POST','/settings/initialize')[0],S(b,'GET','/settings/public')[1].get('mediaServerType'))
def logs(n=25): print(sh('docker','logs','--tail',str(n),'msvc-seerr'))
