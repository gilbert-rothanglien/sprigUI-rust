import {execFileSync} from 'node:child_process'
import {fileURLToPath} from 'node:url'
process.chdir(fileURLToPath(new URL('../',import.meta.url)))
execFileSync(process.execPath,['bench/compare.mjs','fixtures'])
const names=process.argv.slice(2)
if(names.length!==2||names.some(n=>!/^\w+$/.test(n)))throw Error('Expected two snapshot names')
const samples=new Map()
for(let i=0;i<6;i++){
 for(const k of i%2?[1,0]:[0,1]){
  const csv=execFileSync('target/compare/'+names[k]+'-gen.exe',{encoding:'utf8'})
  for(const line of csv.trim().split(/\r?\n/)){
   const [path,count,size,time]=line.split(',')
   if(!samples.has(path))samples.set(path,{count,sizes:[],times:[[],[]]})
   const row=samples.get(path)
   if(row.count!==count)throw Error('Changed breakpoint count')
   row.sizes[k]=+size
   row.times[k].push(+time)
  }
 }
}
console.log('file,variants,old_bytes,new_bytes,old_ns,new_ns')
for(const [file,{count,sizes,times}] of samples){
 const ns=times.map(a=>a.sort((x,y)=>x-y)[3])
 if(ns[1]>ns[0]*1.05)process.exitCode=1
 console.log([file,count,...sizes,...ns].join(','))
}
