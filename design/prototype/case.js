// Made-up investigation, the size of a real one.
const RUNS=[['Baseline','50 users'],['Average 1','400 users'],['Average 2','800 users'],['Stress','1,500 users'],['Peak','1,100 users'],['Endurance','400 users, 8 h']];
// files: kind, title, 'for' | 'against' | '', what it shows, drawing options
const f=(k,t,s,c,o)=>({k,t,s,c,o:o||{}});
const POOL=[
 f('curve','Pool in use','for','All 50 connections are taken at 14:31:04 and never come back.',{sh:'jump',max:58,lim:50,to:50,u:''}),
 f('log','orders-svc log','for','First "pool is full" line is 20 s before latency climbs.',{l:[['14:31:02','borrowed connection 49'],['14:31:04','borrowed connection 50'],['14:31:04','pool is full, 38 waiting',1],['14:31:09','pool is full, 112 waiting',1],['14:31:14','timeout after 5,000 ms',1]]}),
 f('trace','A slow checkout, 14:33','for','2.3 s of 4.2 s is spent waiting for a connection.',{r:[['POST /checkout',0,100,'mute','4.2 s'],['get connection',2,55,'sym','2.3 s'],['SELECT orders',57,40,'thread','1.8 s'],['render',97,2,'evi','60 ms']]}),
 f('curve','Requests waiting','for','Nobody waits before 14:31. 340 wait at the worst point.',{sh:'jump',max:400,to:340,u:'',c:'sym'}),
 f('kv','Slow query','for','Each query holds its connection for 1.9 s.',{v:[['Average','1.9 s',1],['Rows read','4,102,664'],['Returned','12']]}),
 f('bars','Checkout p90 by pool size','for','A bigger pool only delays the problem.',{b:[['20',3.9,1],['50',4.2,1],['100',3.7,1]],u:' s'}),
 f('heat','Latency by users','for','Slow responses begin at the user count that fills the pool.',{}),
 f('curve','Database CPU','against','The database is only at 46%, so it is not simply overloaded.',{sh:'flat',max:100,to:46,u:'%'})];
const X=(id,h,t,b,o)=>({id,t,h,b,...o});
const CASES=[
{n:'Checkout is slow',c:[
 X('a5','chg','Pool raised from 20 to 50','Found by comparing the two JMX files and the deploy log.',{r:[3],w:'Before Stress',by:'bot',ba:['20','50']}),
 X('a1','sym','Checkout p90','30 requests failed after it.',{r:[3],w:'Stress, 14:31',v:'4.2 s',o:'2.2 s over the SLA',m:[.9,1.4,1.7,4.2,3.1,1.5],lim:2,u:' s',to:['a6'],fail:[['POST /payment','14 failed'],['POST /confirm','9 failed'],['GET /receipt','7 failed']]}),
 X('a2','sym','Payment p90','Climbs with checkout, 4 s behind it.',{r:[3],w:'Stress, 14:31',v:'3.1 s',o:'1.1 s over the SLA',m:[.7,.9,1.1,3.1,2.2,.9],lim:2,u:' s',to:['a6']}),
 X('a3','sym','Throughput stuck','Stays at 412 a second while users keep growing.',{r:[3],w:'Stress, 14:32',v:'412/s',o:'600/s expected',m:[21,164,322,412,405,166],lim:600,u:'/s',up:1,to:['a6']}),
 X('a6','hyp','Connection pool exhausted','All 50 connections are in use from 14:31, 20 s before latency climbs.',{r:[3,4],s:'conf',by:'man',files:POOL,to:['a10'],clock:1}),
 X('a7','hyp','Garbage collection pauses','No pause above 40 ms in any log.',{r:[3],s:'out',by:'man',files:[f('log','GC log','against','Longest pause is 38 ms.',{l:[['14:30:51','pause young 12 ms'],['14:31:20','pause young 38 ms'],['14:31:58','pause young 21 ms'],['14:32:30','pause young 19 ms']]}),f('curve','Heap used','against','Flat for the whole run.',{sh:'saw',max:4,to:2.4,u:' GB'})],link:['a1']}),
 X('a8','hyp','Payment provider is slow','Its own time stays at 900 ms in every run.',{r:[3],s:'out',by:'bot',files:[f('bars','Provider time by run','against','The same in all runs.',{b:[['Avg 1',.9],['Avg 2',.9],['Stress',.9]],u:' s'})],link:['a2','h1']}),
 X('a9','hyp','Locks on the orders table','Two long transactions overlap with the climb. Too little data to say more.',{r:[3],s:'open',by:'bot',files:[f('kv','Lock waits','for','Some waiting, but not enough to explain 2 s.',{v:[['Longest','310 ms',1],['Waiting','4'],['Deadlocks','0']]})],next:'The lock wait log for 14:25 to 14:45.',link:['a1']}),
 X('a10','rc','Missing index on orders.customer_id','Each checkout scans 4.1 million rows and holds its connection for 1.9 s.',{r:[3,4],s:'conf',by:'man',files:[f('plan','Query plan','for','A full scan of orders, because there is no index to use.',{}),f('kv','Slow query','for','4.1 million rows read to return 12.',{v:[['Average','1.9 s',1],['Rows read','4,102,664'],['Returned','12']]}),f('log','Schema history','for','The index was dropped by migration 214 in July.',{l:[['02 Jun','213 add orders.channel'],['11 Jul','214 rebuild orders'],['11 Jul','index customer_id dropped',1],['19 Aug','215 add refunds']]})],link:['i2']}),
 X('a11','rec','Add the index, then retest at 1,500 users','Brings checkout back to 1.2 s in a trial on staging.',{by:'man',to:['a10'],eff:'Half an hour',ex:[['Checkout p90','4.2 s','1.2 s'],['Query time','1.9 s','4 ms'],['Pool in use','50 of 50','11 of 50']]}),
 X('a12','que','Which pool size runs in production?','The test used 50. If production still has 20, it breaks earlier.',{by:'bot',link:['a6']}),
 X('a13','note','','Ask the DB team who dropped the index in July.',{by:'man',vis:'Private'})]},
{n:'Search slows above 800 users',c:[
 X('b6','chg','Search index rebuilt with new synonyms','14 September, between the two average runs.',{r:[2],w:'Before Average 2',by:'bot',ba:['1,200 synonyms','31,000 synonyms']}),
 X('b1','sym','Search p90','Gets worse with every step of users.',{r:[2,3],w:'Average 2, 10:12',v:'2.6 s',o:'0.6 s over the SLA',m:[.6,.9,2.6,3.4,2.9,1],lim:2,u:' s',link:['b3']}),
 X('b2','sym','Autocomplete p90','Same start time as search.',{r:[2,3],w:'Average 2, 10:13',v:'1.4 s',o:'0.9 s over the SLA',m:[.1,.2,1.4,1.7,1.5,.2],lim:.5,u:' s',link:['b3']}),
 X('b3','hyp','Search nodes short on CPU','Two of six nodes sit at 96% above 800 users.',{r:[2,3],s:'open',by:'bot',files:[f('curve','CPU, busiest node','for','96% from 10:11, a minute before search slows.',{sh:'jump',max:100,to:96,u:'%',c:'hyp'}),f('heat','CPU by node','for','The load is uneven: two nodes hot, four idle.',{})],next:'The shard layout, to see why two nodes get most of the work.',link:['b1','b2']}),
 X('b4','hyp','31,000 synonyms make every query heavier','The slowdown starts with the first run after the rebuild.',{r:[2,3],s:'sug',by:'bot',why:'Average 1 and Average 2 differ in three things. Only this one touches search, and query time doubled even at 50 users.',files:[f('bars','One search at 50 users','for','Twice as slow after the rebuild, without any load.',{b:[['Before',.21],['After',.44,1]],u:' s'})],link:['b1','b6']}),
 X('b5','hyp','Cold cache after restart','Search stays slow for the whole hour.',{r:[2],s:'out',by:'man',files:[f('curve','Cache hit rate','against','Back to normal after 4 minutes.',{sh:'climb',max:100,to:92,u:'%'})],link:['b1']}),
 X('b7','rec','Spread the shards over all six nodes','Four of six nodes are nearly idle.',{s:'sug',by:'bot',why:'Adding nodes would not help while two of them do most of the work.',eff:'One hour',ex:[['Busiest node','96%','about 60%'],['Search p90','2.6 s','not tested']],to:['b3']}),
 X('b8','que','How many search nodes does production have?','Six were used in the test.',{by:'bot',link:['b3']})]},
{n:'Login fails for 40 seconds',c:[
 X('c7','chg','Token service 2.3 to 2.4','Released two days before the stress run.',{r:[3],w:'Before Stress',by:'bot',ba:['2.3','2.4']}),
 X('c1','sym','Login fails for 40 s','118 requests failed after it.',{r:[3],w:'Stress, 14:44',v:'100%',o:'errors, 1% allowed',m:[0,0,.1,100,.2,0],lim:1,u:'%',to:['c3'],fail:[['GET /cart','52 failed'],['POST /checkout','41 failed'],['GET /account','25 failed']]}),
 X('c3','hyp','The token service restarted','It came back 41 s later, the same length as the failure.',{r:[3],s:'conf',by:'man',files:[f('log','Kubernetes events','for','Killed at 14:44:07, ready again at 14:44:48.',{l:[['14:44:07','token-7d9 OOMKilled',1],['14:44:09','token-7d9 restarting'],['14:44:48','token-7d9 ready']]}),f('curve','Token service memory','for','Hits its 512 MB limit just before.',{sh:'climb',max:560,lim:512,to:512,u:' MB'})],to:['c5']}),
 X('c4','hyp','A rate limit kicked in','No 429 responses anywhere.',{r:[3],s:'out',by:'bot',files:[f('kv','Response codes','against','Only connection errors.',{v:[['429','0'],['503','0'],['No answer','118',1]]})],link:['c1']}),
 X('c5','rc','Token service only has 512 MB','Version 2.4 keeps every issued token in memory.',{r:[3],s:'conf',by:'man',files:[f('code','Release notes 2.4','for','The new cache has no size limit.',{l:[[' ','Changes in 2.4'],['+','keep issued tokens in memory'],[' ','no maximum size yet']]})]}),
 X('c6','rec','Limit the token cache, and give it 1 GB','The limit is the real fix. The memory buys time.',{by:'man',to:['c5'],eff:'One day',ex:[['Restarts per run','1','0 expected'],['Memory at 1,500 users','512 MB','not tested']]})]},
{n:'Errors at peak',c:[
 X('f7','chg','Autoscaling limit 6 to 10','Changed for the peak run only.',{r:[4],w:'Before Peak',by:'man',ba:['6 pods','10 pods']}),
 X('f1','sym','503 on checkout','Starts 90 s into the peak.',{r:[4],w:'Peak, 11:02',v:'2.4%',o:'1% allowed',m:[0,0,.2,.9,2.4,0],lim:1,u:'%',to:['f3']}),
 X('f2','sym','Traffic doubles by itself','The scripts send 1,100 users of load. The app sees twice that.',{r:[4],w:'Peak, 11:03',v:'2.1×',o:'1.0× expected',m:[1,1,1,1.3,2.1,1],lim:1.1,u:'×',to:['f3']}),
 X('f3','hyp','The gateway gives up and tries again','It waits 3 s, then sends the same checkout twice more.',{r:[4],s:'conf',by:'bot',files:[f('trace','One checkout, sent three times','for','Two extra copies, each after exactly 3 s.',{r:[['first try',0,33,'thread','3.0 s'],['second try',33,33,'thread','3.0 s'],['third try',66,32,'fix','2.9 s']]}),f('kv','Requests per order','for','2.1 on average during the peak.',{v:[['Average','2.1',1],['Highest','3'],['In Average 1','1.0']]})],to:['f4']}),
 X('f6','hyp','New pods start too slowly','A pod needs 70 s before it takes traffic.',{r:[4],s:'open',by:'man',files:[f('curve','Pods ready','for','Six pods until 11:04, although ten were asked for.',{sh:'jump',max:12,lim:10,to:10,u:''})],next:'A peak run with ten pods already started.',link:['f1','f7']}),
 X('f4','rc','Gateway timeout is shorter than checkout','3 s at the gateway, 4.2 s for a slow checkout.',{r:[4],s:'conf',by:'man',files:[f('code','gateway.yaml','for','Three tries, 3 s each.',{l:[[' ','route: /checkout'],[' ','timeout: 3s',1],[' ','retries: 2',1]]})],link:['a1']}),
 X('f5','rec','Wait 10 s and never resend a checkout','A repeated checkout can charge twice.',{by:'man',to:['f4'],eff:'Half an hour',ex:[['503 errors','2.4%','below 0.1%'],['Requests per order','2.1','1.0']]})]},
{n:'Memory climbs for 8 hours',c:[
 X('e1','sym','orders-svc memory','Never comes back down, even at night load.',{r:[5],w:'Endurance, 22:00',v:'+240 MB',o:'every hour',m:[0,0,5,12,8,240],lim:20,u:' MB',link:['e4']}),
 X('e2','sym','Time spent collecting garbage','9% at the end of the run.',{r:[5],w:'Endurance, 04:00',v:'9%',o:'1% at the start',m:[1,1,1,2,2,9],lim:5,u:'%',link:['e4']}),
 X('e3','sym','Checkout drifts','Still inside the SLA, but not for a second night.',{r:[5],w:'Endurance, 05:30',v:'1.9 s',o:'0.1 s left',m:[.9,1.4,1.7,4.2,3.1,1.9],lim:2,u:' s',link:['e4']}),
 X('e4','hyp','Abandoned carts are never removed','Carts in memory grow in step with the heap.',{r:[5],s:'open',by:'man',files:[f('curve','Carts in memory','for','Only ever goes up.',{sh:'climb',max:90,to:84,u:'k'}),f('curve','Heap used','for','Same shape as the carts.',{sh:'climb',max:4,lim:4,to:3.8,u:' GB',c:'hyp'})],next:'A heap dump screenshot from the last hour.',link:['e1']}),
 X('e5','hyp','A metrics label with the order number','One new time series for each order would also grow forever.',{r:[5],s:'sug',by:'bot',why:'The metrics endpoint returned 1.2 MB in the first hour and 19 MB in the last. A label holding the order number would do that.',files:[f('bars','Size of the metrics page','for','16 times bigger after 8 hours.',{b:[['Hour 1',1.2],['Hour 4',9.8,1],['Hour 8',19,1]],u:' MB'})],link:['e1']}),
 X('e6','hyp','Just the cache warming up','Would have levelled off within an hour.',{r:[5],s:'out',by:'man',link:['e1']}),
 X('e7','que','How long should an abandoned cart live?','The answer becomes the fix.',{by:'bot',link:['e4']}),
 X('e8','rec','Expire carts after the time you decide','Waits for the open question.',{s:'sug',by:'bot',why:'Every cart in memory older than 30 minutes was never opened again in this run.',eff:'Two hours',ex:[['Growth per hour','240 MB','near 0']],to:['e4']})]},
{n:'The test itself',c:[
 X('d1','sym','Injector 3 ran out of memory','It stopped sending load for 12 minutes.',{r:[3],w:'Stress, 14:52',v:'4 GB',o:'of 4 GB used',m:[1.1,1.4,1.9,4,2.2,2],lim:3.5,u:' GB',to:['d3']}),
 X('d2','sym','14:50 to 15:02 is unreliable','Left out of every number on this board.',{r:[3],w:'Stress, 14:50',v:'12 min',o:'of 60 min',link:['d1']}),
 X('d3','hyp','A listener keeps every response','The only injector with View Results Tree on.',{r:[3],s:'conf',by:'bot',files:[f('code','checkout.jmx, line 1,204','for','Switched on in the file used by injector 3.',{l:[[' ','ResultCollector'],['+','View Results Tree',1],[' ','enabled: true',1]]})],to:['d4']}),
 X('d6','hyp','Too many threads on one injector','The other three carried the same 375.',{r:[3],s:'out',by:'man',link:['d1']}),
 X('d4','rc','View Results Tree was left on','Someone was debugging and saved the file.',{r:[3],s:'conf',by:'man',files:[f('kv','Difference between injectors','for','Same script, except for one listener.',{v:[['Listeners','1',1],['Others','0'],['Threads','375']]})]}),
 X('d5','rec','Remove the listener and repeat the stress run','Also add a check that refuses it.',{by:'man',to:['d4'],eff:'One run',ex:[['Injector memory','4 GB','about 1.4 GB']]}),
 X('d7','note','','Tell the client the stress run will be repeated. The findings stand without those 12 minutes.',{by:'man'})]},
{n:'Order export times out',c:[
 X('i1','sym','Export stops at 30 s','Every export of more than a month.',{r:[2,3],w:'Average 2, 10:40',v:'30 s',o:'10 s allowed',m:[4,11,30,30,30,12],lim:10,u:' s',link:['i2']}),
 X('i2','rc','The same missing index as checkout','The export filters on the same column.',{r:[2,3],s:'sug',by:'bot',why:'Both queries filter on orders.customer_id, and both plans show the same full scan. One index would fix both.',files:[f('plan','Export query plan','for','The same full scan of orders.',{})],link:['i1','a10']}),
 X('i4','que','Does anyone use the export during the day?','If not, it can wait.',{by:'man',link:['i1']})]},
{n:'Product images are slow',c:[
 X('g1','sym','Images p90','Only in the runs with more than 400 users.',{r:[2,3],w:'Average 2, 10:05',v:'1.8 s',o:'0.8 s over the SLA',m:[.2,.4,1.8,2.4,2.1,.4],lim:1,u:' s',link:['g2']}),
 X('g2','hyp','The test skips the CDN','Requests go straight to the web servers. Real customers would not notice this.',{r:[2,3],s:'open',by:'man',files:[f('log','Web server log','for','No CDN header on any image request.',{l:[['10:05:11','GET /img/8812 direct',1],['10:05:11','GET /img/2207 direct',1],['10:05:12','GET /img/9041 direct',1]]})],next:'One run through the CDN.',link:['g1']}),
 X('g3','hyp','Images are not compressed','They are, at 82 kB on average.',{r:[2],s:'out',by:'bot',link:['g1']}),
 X('g4','que','Should the test go through the CDN?','It costs money, but it is closer to real life.',{by:'man',link:['g2']})]},
{n:'Payment sandbox',c:[
 X('h1','sym','Payment never below 900 ms','Even with one user.',{r:[0,1,2,3],w:'All runs',v:'900 ms',o:'at best',m:[900,900,910,920,910,900],lim:950,u:' ms',link:['h2']}),
 X('h2','hyp','The sandbox is slower than the real thing','The provider says 250 ms in production.',{r:[0,1],s:'open',by:'man',next:'Real payment times from production.',link:['h1']}),
 X('h3','note','','Provider contact replied: the sandbox is limited on purpose.',{by:'man',vis:'Private'})]},
{n:'Everything else that changed',c:[
 X('j1','chg','Java 21.0.4 to 21.0.5','No difference found in any run.',{w:'Before Average 2',by:'bot',ba:['21.0.4','21.0.5']}),
 X('j2','chg','Log level set to debug','Only on orders-svc. Costs about 3% CPU.',{w:'Before Stress',by:'bot',ba:['info','debug']}),
 X('j3','chg','New cart switched on for everyone','Was 10% of users before.',{w:'Before Endurance',by:'man',ba:['10%','100%']}),
 X('j4','chg','Test data refreshed','Orders table grew from 3.2 to 4.1 million rows.',{w:'Before Average 1',by:'bot',ba:['3.2 M','4.1 M'],link:['a10']}),
 X('j5','note','','Peak was run in the morning on purpose, so backups are not in it.',{by:'man'})]}
];
const TALK={
 a6:[['Lena','14:02 yesterday','Could this just be the database being overloaded?'],['ai','14:03 yesterday','Not by itself. The database sits at 46% CPU while the pool is full [8]. The connections are held by one slow query [5], so they wait on that and not on the machine.'],['You','14:20 yesterday','Good enough for me. Confirming, with the index as the cause.']],
 a10:[['ai','16:40 yesterday','Migration 214 dropped the index on 11 July [3]. The baseline ran in September, so it was already missing then. The baseline passed because 50 users never fill the pool.']],
 b3:[['You','09:12','Why only two nodes?'],['ai','09:12','I can\'t tell from what is here. The shard layout would answer it. If the two busy nodes hold the large shards, adding nodes won\'t help.']]};
const HIST={a6:[['bot','Suggested this from the JTL alone','Thursday 14:52'],['man','You accepted it as an idea','Thursday 15:10'],['man','Lena added 3 files','Friday 09:41'],['bot','Reconcile found 4 more for it and 1 against','Friday 09:44'],['man','You confirmed it','Friday 14:21']]};
const ASK={
 a6:[['What speaks against this?','One file does. Database CPU stays at 46% [8]. That rules out a database that is simply too small, but it doesn\'t rule out the pool. If anything it points to connections being held, not worked.'],['When exactly did it start?','At 14:31:04. That is the first "pool is full" line in the log [2], and the pool curve reaches 50 in the same second [1]. Checkout p90 passes the SLA 20 seconds later.'],['Explain it for the client','"During the stress test, the order service ran out of database connections. New orders had to queue for one, which more than tripled the checkout time. The cause is a slow query, not the size of the servers."']],
 '*':[['What would settle this?',''],['What speaks against this?',''],['Explain it for the client','']]};

// files nobody has put on a card yet
const LOOSE=[
 {...f('heat','search-nodes.png','for','The same two nodes are hot again, the other four are idle.',{}),at:'14:38',from:'read from the clock in the picture',guess:'b3',size:'412 KB'},
 {...f('curve','heap-08h.png','for','Memory is at 3.8 GB after eight hours and still climbing.',{sh:'climb',max:4,lim:4,to:3.8,u:' GB',c:'hyp'}),at:'05:52',from:'from the file name',guess:'e4',size:'288 KB'},
 {...f('trace','trace-refund.json','for','Almost all of the 2.9 s is one query on refunds.',{r:[['POST /refund',0,100,'mute','2.9 s'],['get connection',1,3,'evi','40 ms'],['SELECT refunds',5,88,'thread','2.6 s'],['render',95,3,'evi','70 ms']]}),at:'14:35',from:'from the trace',guess:'',size:'18 KB'},
 {...f('kv','node-config.png','','Production runs eight search nodes, the test had six.',{v:[['Search nodes','8',1],['Memory each','16 GB'],['Shards','12']]}),at:'',from:'',guess:'b8',size:'196 KB'}];
