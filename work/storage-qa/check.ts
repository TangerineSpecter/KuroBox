import {createApp,nextTick} from "vue";
import {createPinia} from "pinia";
import Storage from "@/components/gallery/StorageSettings.vue";
import "@/styles/theme.css";
const calls:string[]=[];
const sample={total:522190848,classifier:93323264,paint:122683392,cache:135266304,warnings:[],details:[{label:'缩略图',path:'/fixture/cache',bytes:8192}]};
window.__TAURI_INTERNALS__={invoke:async (name,args)=>{
 if(name==='storage_report')return sample;
 if(name==='clean_storage'){calls.push(args.action);return {...sample,cache:0,total:sample.total-sample.cache,released:sample.cache};}
}};
const wait=()=>new Promise(resolve=>setTimeout(resolve,70));
const click=(name:string)=>{let b=Array.from(document.querySelectorAll('button')).find(x=>x.innerText.trim()===name);if(!b)throw Error(name);b.click()};
async function run(){
 createApp(Storage,{revision:0}).use(createPinia()).mount('#app');
 await wait();
 if(document.querySelectorAll('.meter span').length!==3)throw Error('rows');
 click("查看详情");await wait();
 if(!document.body.innerText.includes('/fixture/cache'))throw Error('details');
 click('清除全部数据并退出');await wait();click('取消');await wait();
 click('清空扫描记录');await wait();click('取消');await wait();
 click('清理缓存');await wait();click('确认清理缓存');await wait();
 if(calls.join()!=='cache'||!document.body.innerText.includes('清理完成'))throw Error('actions');
 if(document.body.scrollWidth>window.innerWidth)throw Error('overflow');
 document.title='PASS'
}
run().catch(e=>document.title='FAIL '+e)
