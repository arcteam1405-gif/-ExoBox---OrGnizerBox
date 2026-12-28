import assert from 'node:assert/strict';
import {registerBatch, registerLibraryItem} from '../src/components/organizer/model';
import {workIdentityKey} from '../src/utils/libraryVersions';
import type {MediaItem} from '../src/types/media';
const film = {id:'old', mediaType:'movie', title:'Saved', notes:'mine', sourcePath:'G:/x.mkv', mediaFiles:{posterPath:'local'}, organizationStatus:'moved',year:null} as MediaItem;
const tv = {...film,mediaType:'series',mediaRole:'episode',seriesId:'dark',seasonNumber:0,episodeNumber:1} as MediaItem;
const incoming={...film,id:'new', title:'auto',notes:undefined,mediaFiles:{},organizationStatus:'ready'} as MediaItem;
const saved = registerLibraryItem([film],incoming).item;
const checks = [
 saved.notes==='mine', saved.title==='Saved', saved.mediaFiles?.posterPath==='local', saved.organizationStatus==='moved',
 saved.id==='old', registerLibraryItem([film],incoming,true).item.notes==='mine',
 workIdentityKey(film)!==workIdentityKey({...film,id:'other',sourcePath:'F:/z.mp4'}),
 workIdentityKey(tv)!==workIdentityKey({...tv,episodeNumbers:[1,2]}),
 workIdentityKey(tv)!==workIdentityKey({...tv,episodeDate:'2024-01-01'}),
 workIdentityKey({...tv,episodeNumbers:[2,1]})===workIdentityKey({...tv,episodeNumbers:[1,2]}),
 workIdentityKey(tv)!==workIdentityKey({...tv,seasonNumber:null})
];
assert.deepEqual(checks,checks.map(()=>true));
const batch=registerBatch([film],Array.from({length:100},(_,i)=>({...incoming,id:'fresh'+i})));
assert.equal(batch.list.length,1);
assert.deepEqual(batch.items.map(x=>[x.id,x.notes]),[['old','mine']]);
console.log('13 Astra identity checks passed');
