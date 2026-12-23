import WebKit
_ = NSApplication.shared
let config=WKWebViewConfiguration()
config.websiteDataStore = .nonPersistent()
let web=WKWebView(frame:NSRect(x:0,y:0,width:470,height:780),configuration:config)
let raw=try String(contentsOfFile:"work/storage-qa/dist/qa.js",encoding:.utf8)
let js = "try {"+raw+"}catch(e){document.title='FAIL '+String(e)+' '+e.stack}"
let css=try String(contentsOfFile:"work/storage-qa/dist/qa.css",encoding:.utf8)
web.loadHTMLString("<style>"+css+"</style><div id='app'></div><script>window.onerror=(m)=>document.title='FAIL '+m;</script><script>"+js+"</script>",baseURL:nil)
let deadline=Date().addingTimeInterval(12)
while (web.title ?? "").isEmpty && Date()<deadline {RunLoop.main.run(until:Date().addingTimeInterval(0.1))}
print(web.title ?? "timeout")
exit(web.title=="PASS" ? 0 : 1)
