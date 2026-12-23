import {build} from 'vite';
await build({define:{"process.env.NODE_ENV":JSON.stringify("production")},build:{outDir:"work/storage-qa/dist",lib:{entry:"work/storage-qa/check.ts",name:"QA",formats:["iife"],fileName:()=>"qa.js",cssFileName:"qa"}}})
