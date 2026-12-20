import fs from 'node:fs'
import {execFileSync} from 'node:child_process'
import {createHash} from 'node:crypto'
import {fileURLToPath} from 'node:url'
process.chdir(fileURLToPath(new URL('../',import.meta.url)))
const dir='target/compare/'
const embedded=process.argv[2]==='--embedded'
const names=process.argv.slice(embedded?3:2)
if((names.length<2&&names[0]!=='fixtures')||new Set(names).size!==names.length||names.some(n=>!/^\w+$/.test(n)))throw Error('Supply distinct build names, baseline first')
const hash=data=>createHash('sha256').update(data).digest('hex')
const median=a=>a.toSorted((x,y)=>x-y)[Math.floor(a.length/2)]
const stress=dir+'cards.html'
fs.writeFileSync(stress,`<!doctype html><meta charset="utf-8"><style>
body{background:#eff6ff;font-family:Georgia;color:#272738}
p{padding:8px;margin:4px;background:white}strong{color:#108358;font-family:Consolas}
@media(min-width:500px){p{padding:16px}}
@media(min-width:901px){p{padding:8px}}
</style>`+Array.from({length:64},(_,i)=>`<p class="item"><strong>Frame ${i}</strong> Café • 東京 🌿 <em>Ready</em></p>`).join(''))
if(names[0]==='fixtures')process.exit(0)
const files=embedded?['pages/index.html']:['pages/check.html','pages/index.html','../example/image-converter/ui/index.html',stress]
const inputs=[...files,'pages/journal.css',...(embedded?[]:['../example/image-converter/ui/style.css','../example/image-converter/ui/parts/slider.html'])]
const digest=()=>inputs.map(p=>hash(fs.readFileSync(p))).join(' ')
const signature=digest()
const raw=['file,width,round,build,compile_ns,layout_ns,paint_ns,calls,bytes']
const report=[]
for(const file of files)for(const w of [410,1040]){
 let reference
 const rows=names.map(()=>[])
 for(let round=0;round<names.length*2;round++){
  for(let j=0;j<names.length;j++){
   const k=(Math.floor(round/2)+(round%2?names.length-1-j:j))%names.length
   const id=names[k], out=dir+'frame.raw'
   const csv=execFileSync(dir+id+(embedded?'-embedded-probe.exe':'-probe.exe'),[file,String(w),out],{encoding:'utf8'}).trim()
   const frame=fs.readFileSync(out)
   if(frame.length!==w*700*8||new Set(frame.subarray(0,w*700*4)).size<5)throw Error('Incomplete or blank render')
   reference??=frame
   if(!reference.equals(frame)){
    fs.writeFileSync(dir+'expected.raw',reference)
    throw Error('Pixel mismatch '+[file,w,id])
   }
   for(const line of csv.split(/\r?\n/)){
    const r=line.split(',').map(Number)
    if(r.length!==5||!r.every(Number.isFinite))throw Error(line)
    rows[k].push([...r,r[0]+r[1]+r[2]])
    raw.push([file,w,round,id,line].join(','))
   }
  }
 }
 const stats=rows.map(samples=>samples[0].map((_,i)=>median(samples.map(s=>s[i]))))
 const bad=stats.some((r,k)=>k>0&&[stats[0],stats[k-1]].some(b=>r[5]>b[5]*1.05||r[4]>b[4]*1.01||r[3]>b[3]||r.slice(0,3).some((v,i)=>v>b[i]*1.10+10000)))
 if(bad)process.exitCode=1
 console.log(file,w,bad?'REJECT':'PASS',stats.map(r=>[Math.round(r[5]/1000),r[3]].join('/')).join(' '))
 report.push({file,w,hash:hash(reference),bad,stats})
}
if(signature!==digest())throw Error('Inputs changed')
const pair=dir+names.join('-')
if(embedded){
 const live=JSON.parse(fs.readFileSync(pair+'.json','utf8'))
 if(live.signature.split(' ')[1]!==signature.split(' ')[0]||live.signature.split(' ')[4]!==signature.split(' ')[1])
  throw Error('Journal inputs differ from the corresponding live benchmark')
 for(const frame of report){
  const match=live.report.find(x=>x.file===frame.file&&x.w===frame.w)
  if(match?.hash!==frame.hash)throw Error('Live and embedded journal pixels differ at '+frame.w)
 }
}
const base=pair+(embedded?'-embedded':'')
fs.writeFileSync(base+'.csv',raw.join('\n'))
fs.writeFileSync(base+'.json',JSON.stringify({signature,names,report},null,2))




