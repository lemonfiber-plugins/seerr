"""Whether a film without an nfo gets its provider ids in a library made as our adapter makes it, and in one naming its fetchers."""
import os,sys,pathlib
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import lab
DATA=pathlib.Path('/tmp/ids'); KIND=sys.argv[1]
def up(name,image,port,*env):
    lab.sh('docker','rm','-fv',name,ok=False); lab.sh('docker','run','-d','--name',name,'--network',lab.NET,'-v',f'{DATA}:/data','-p',f'127.0.0.1::{port}',image); return lab.at(name,port)
lab.up=up
from lab import *
def film(folder,file):
    d=DATA/folder; d.mkdir(parents=True,exist_ok=True)
    sh('ffmpeg','-loglevel','error','-y','-f','lavfi','-i','testsrc=duration=150:size=640x360:rate=5','-c:v','libx264','-preset','ultrafast',str(d/file))
film('a/The Matrix Reloaded (2003)','The Matrix Reloaded (2003).mkv'); film('b/The Matrix Revolutions (2003)','The Matrix Revolutions (2003).mkv'); film('tv/Chernobyl (2019)/Season 01','Chernobyl S01E01.mkv'); sh('chmod','-R','a+rwX',str(DATA))
sh('docker','network','create',NET,ok=False); m=media(KIND)
def lib(name,kind,path,options): print('library',name,call(m['base'],'POST',f'/Library/VirtualFolders?name={name}&collectionType={kind}&paths=%2Fdata%2F{path}&refreshLibrary=true',{'LibraryOptions':options},Authorization=m['auth'])[0])
print('what it can fetch from',str(call(m['base'],'GET','/Libraries/AvailableOptions?LibraryContentType=movies',Authorization=m['auth'])[1])[:1200])
lib('Empty','movies','a',{}); lib('Series','tvshows','tv',{})
lib('Named','movies','b',{'EnableInternetProviders':True,'TypeOptions':[{'Type':'Movie','MetadataFetchers':['TheMovieDb','The Open Movie Database'],'MetadataFetcherOrder':['TheMovieDb','The Open Movie Database'],'ImageFetchers':['TheMovieDb'],'ImageFetcherOrder':['TheMovieDb']}]})
for t in (30,60,90,120):
    time.sleep(30); r=call(m['base'],'GET','/Items?Recursive=true&IncludeItemTypes=Movie,Series,Episode&Fields=ProviderIds&api_key='+m['key'])[1]; print('after',t,[(i['Name'],i['Type'],i.get('ProviderIds')) for i in r.get('Items',[])])
for v in call(m['base'],'GET','/Library/VirtualFolders',Authorization=m['auth'])[1]: print('HOLDS',v['Name'],{k:x for k,x in (v.get('LibraryOptions') or {}).items() if k in('EnableInternetProviders','TypeOptions','MetadataSavers','LocalMetadataReaderOrder','DisabledLocalMetadataReaders','PreferredMetadataLanguage','MetadataCountryCode')})
import subprocess as s; o=s.run(['docker','logs',at and ('msvc-emby' if KIND=='emby' else 'msvc-jf')],capture_output=True,text=True); t=(o.stdout+o.stderr).splitlines(); print('LOG',*[l[:240] for l in t if any(w in l.lower() for w in('moviedb','tmdb','omdb','error','provider'))][-25:],sep='\n')
