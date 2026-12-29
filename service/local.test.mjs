// Actual standalone native HTTP entrypoint test, no preview data restrictions.
import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {createServer} from "node:net";
import {request as httpRequest} from "node:http";
import {randomBytes} from "node:crypto";
import {mkdtemp,writeFile,rm} from "node:fs/promises";
import {tmpdir} from "node:os";
import {resolve} from "node:path";
const dir=import.meta.dirname,state=await mkdtemp(resolve(tmpdir(),"cast-api-test-"));
const token=randomBytes(32).toString("hex"),file=resolve(state,"token");await writeFile(file,token,{mode:0o600});
const socket=createServer();await new Promise((r,j)=>socket.listen(0,"127.0.0.1",r).once("error",j));
const port=socket.address().port;await new Promise(r=>socket.close(r));
const origin="http://127.0.0.1:"+port;
const child=spawn("sh",[resolve(dir,"run-local.sh")],{cwd:dir,env:{...process.env,CAST_API_TOKEN_FILE:file,CAST_LISTEN:"127.0.0.1:"+port},stdio:["ignore","pipe","pipe"],detached:true});
let diagnostics="";child.stderr.on("data",b=>diagnostics+=b.toString());child.stdout.on("data",b=>diagnostics+=b.toString());
async function stop(p){
 if(p.exitCode===null&&p.signalCode===null){
   await new Promise(resolve=>{
     const timer=setTimeout(()=>{try{process.kill(-p.pid,"SIGKILL")}catch{}resolve()},3000);
     p.once("exit",()=>{clearTimeout(timer);resolve()});
     try{process.kill(-p.pid,"SIGTERM")}catch{clearTimeout(timer);resolve()}
   });
 }
 p.stdout.destroy();p.stderr.destroy();
}
let passed=0;const status=async(p,n)=>{const r=await p;assert.equal(r.status,n,await r.clone().text());passed++;return r};
const post=(path,input,auth=token,extra={})=>fetch(origin+path,{method:"POST",headers:{"content-type":"application/json",...(auth?{authorization:"Bearer "+auth}:{}),...extra},body:typeof input==="string"?input:JSON.stringify(input)});
try{
 let ready=false;for(let i=0;i<80&&!ready;i++){if(child.exitCode!==null)throw Error(diagnostics);try{ready=(await fetch(origin+"/health",{signal:AbortSignal.timeout(200)})).ok}catch{}if(!ready)await new Promise(r=>setTimeout(r,100))}
 assert.ok(ready,diagnostics);
 assert.deepEqual(await(await status(fetch(origin+"/health"),200)).json(),{ok:true,service:"cast-api",version:1});
 assert.equal((await(await status(fetch(origin+"/contract.json"),200)).json()).hosted_webfold_auth,false);
 const h=Array.from({length:24},(_,i)=>i+1),input={history:h,season:3,horizon:2};
 await status(post("/v1/forecast",input,null),401);
 await status(post("/v1/forecast",input,"incorrect"),401);
 const r=await(await status(post("/v1/forecast",input),200)).json();
 assert.deepEqual(r.forecast.seasonal_naive,[22,23]);assert.equal(r.forecast.prediction.length,2);
 assert.equal(r.retained,false);assert.equal(r.pretrained,false);
 const second=await(await status(post("/v1/forecast",{...input,history:h.map(v=>v+100)}),200)).json();
 assert.notDeepEqual(second.forecast.prediction,r.forecast.prediction);
 const back={...input,first_origin:16,stride:2,windows:2};
 const a=await(await status(post("/v1/backtest",back),200)).json();
 assert.equal(a.retrospective,true);assert.equal(a.windows.length,2);
 const changed=h.slice();changed[16]+=1000;
 const b=await(await status(post("/v1/backtest",{...back,history:changed}),200)).json();
 assert.deepEqual(a.windows[0].forecast,b.windows[0].forecast);assert.notEqual(a.windows[0].mae,b.windows[0].mae);
 await status(post("/v1/forecast",{...input,history:[1]}),422);
 await status(post("/v1/forecast",{...input,history:new Array(2049).fill(1)}),422);
 await status(post("/v1/forecast",{...input,history:new Array(24).fill(1e100)}),422);
 await status(post("/v1/backtest",{...back,stride:1}),422);
 await status(post("/v1/forecast",'{"history":[],"history":[],"season":1,"horizon":1}'),400);
 await status(post("/v1/forecast",{...input,extra:true}),400);
 await status(post("/v1/forecast","x".repeat(64*1024+1)),413);
 await status(post("/v1/forecast",input,token,{origin:"https://not-your-origin.example"}),403);
 await status(post("/v1/forecast?x=1",input),404);
 await status(fetch(origin+"/v1/forecast"),404);
 // A partial admitted request occupies the sole body/compute slot.
 const payload=JSON.stringify(input);
 let partial;
 const first=new Promise((resolve,reject)=>{
   partial=httpRequest(origin+"/v1/forecast",{method:"POST",headers:{"content-type":"application/json","content-length":Buffer.byteLength(payload),authorization:"Bearer "+token}},r=>{r.resume();r.on("end",()=>resolve(r.statusCode))});
   partial.on("error",reject);partial.write(payload.slice(0,1));
 });
 try {
   let busy=false;for(let i=0;i<20&&!busy;i++){await new Promise(r=>setTimeout(r,10));const response=await post("/v1/forecast",input);busy=response.status===429;await response.text();}
   assert.ok(busy,"one admitted partial request must occupy sole slot");passed++;
   partial.end(payload.slice(1));assert.equal(await first,200);passed++;
 }finally{partial.destroy();}
 const wide=Array.from({length:2048},(_,i)=>100+ Math.sin(i*2*Math.PI/24)*5+i*.02);
 const t=performance.now();
 const max=await(await status(post("/v1/forecast",{history:wide,season:24,horizon:32}),200)).json();
 const elapsed=performance.now()-t;
 assert.equal(max.forecast.prediction.length,32);
 console.log("bounded 2048-point forecast HTTP elapsed ms",elapsed.toFixed(2),"(single debug build measurement, not production benchmark)");
 // A weak configured token must leave the actual service unavailable, not
 // open or issue an authorization. Relaunch the same self-host entrypoint.
 await stop(child);await writeFile(file,"a".repeat(64),{mode:0o600});
 const weak=spawn("sh",[resolve(dir,"run-local.sh")],{cwd:dir,env:{...process.env,CAST_API_TOKEN_FILE:file,CAST_LISTEN:"127.0.0.1:"+port},stdio:["ignore","pipe","pipe"],detached:true});
 weak.stderr.resume();weak.stdout.resume();
 try{
   let available=false;for(let i=0;i<80&&!available;i++){if(weak.exitCode!==null)break;try{available=(await fetch(origin+"/health",{signal:AbortSignal.timeout(200)})).status===503}catch{}if(!available)await new Promise(r=>setTimeout(r,100))}
   assert.ok(available,"weak secret must fail closed");
   await status(fetch(origin+"/health"),503);
   await status(post("/v1/forecast",input,"a".repeat(64)),503);
 }finally{await stop(weak)}
 assert.ok(!diagnostics.includes(token),"token must not appear in process output");
 console.log("PASS",passed,"actual native HTTP API assertions (caller data, Rust Cast, operator bearer, no external services)");
}finally{
 await stop(child);await rm(state,{recursive:true,force:true});
}
