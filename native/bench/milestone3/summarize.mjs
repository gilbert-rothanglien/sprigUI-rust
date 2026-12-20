import fs from 'node:fs'
import {fileURLToPath} from 'node:url'
process.chdir(fileURLToPath(new URL('../../',import.meta.url)))
const dir='target/compare/'
const raw=['experiment,run,build,rust_ms,launch_ms,private_bytes,working_set']
const summary=['experiment,pairs,baseline_ms,candidate_ms,baseline_ws,candidate_ws,baseline_private,candidate_private,baseline_exe,candidate_exe']
for(const id of ['win3','dc3','ime3','fast3','present3','parallel3','idle3','bitmap3','wic3','section3','agile3','sync3','final3']){
 const path=dir+'base3-'+id+'-startup.csv'
 if(!fs.existsSync(path))continue
 const lines=fs.readFileSync(path,'utf8').trim().split(/\r?\n/).slice(1).map(line=>line.replaceAll('"',''))
 raw.push(...lines.map(line=>id+','+line))
 const samples=lines.map(line=>line.split(',')).filter(r=>Number(r[0])>0)
 const builds=['base3',id]
 const pairs=samples.length/2
 const medians=[3,5,4].flatMap(i=>builds.map(b=>{
  const values=samples.filter(r=>r[1]===b).map(r=>Number(r[i])).sort((a,b)=>a-b)
  if(values.length!==pairs||pairs%2!==1)throw Error(path)
  return values[Math.floor(pairs/2)]
 }))
 summary.push([id,pairs,...medians,...builds.map(b=>fs.statSync(dir+b+'.exe').size)].join(','))
}
fs.writeFileSync('bench/milestone3/startup.csv',raw.join('\n')+'\n')
fs.writeFileSync('bench/milestone3/summary.csv',summary.join('\n')+'\n')
console.log(summary.at(-1))
