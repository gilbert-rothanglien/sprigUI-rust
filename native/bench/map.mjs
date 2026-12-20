// Estimate attribution by the first crate path in each Rust v0 symbol.
import fs from 'node:fs'
const map=fs.readFileSync(process.argv[2],'utf8')
const symbols=new Map([[0,'unattributed']])
let end=0
for(const line of map.split(/\r?\n/)){
 const section=line.match(/^ 0001:([\da-f]+)\s+([\da-f]+)H\s+\S+\s+CODE/i)
 if(section)end=Math.max(end,parseInt(section[1],16)+parseInt(section[2],16))
 const sym=line.match(/^ 0001:([\da-f]+)\s+(\S+)\s+[\da-f]{16}\s/i)
 if(!sym)continue
 const crate=sym[2].match(/^_R.*?C(?:s[0-9a-zA-Z]+_)?(\d+)_?([a-zA-Z_]\w*)/)
 const name=crate?crate[2].slice(0,Number(crate[1])):'unattributed'
 const addr=parseInt(sym[1],16)
 if(!symbols.has(addr)||symbols.get(addr)==='unattributed')symbols.set(addr,name)
}
if(!end||symbols.size<2)throw Error('Expected MSVC map with code in 0001')
const sorted=[...symbols.keys()].sort((a,b)=>a-b)
const bytes=new Map()
sorted.forEach((addr,i)=>{
 const name=symbols.get(addr)
 bytes.set(name,(bytes.get(name)||0)+(sorted[i+1]??end)-addr)
})
console.log('crate,estimated_code_bytes')
for(const [name,n] of [...bytes].sort((a,b)=>b[1]-a[1]))console.log(name+','+n)
