//! A test plan with a made-up credential in every place one can hide.

/// Each planted credential, with where it is. None of them may leave the parser.
pub const PLANTED: [(&str, &str); 41] = [
    ("Authorization Manager", "planted-01"),
    ("JDBC connection", "planted-02"),
    ("database address", "planted-03"),
    ("Authorization header", "planted-04"),
    ("Cookie header", "planted-05"),
    ("API key header", "planted-06"),
    ("Cookie Manager", "planted-07"),
    ("user defined variable", "planted-08"),
    ("request parameter", "planted-09"),
    ("JSON body", "planted-10"),
    ("XML body", "planted-11"),
    ("form body", "planted-12"),
    ("query in a path", "planted-13"),
    ("login in an address", "planted-14"),
    ("Groovy assignment", "planted-15"),
    ("Groovy variable", "planted-16"),
    ("text in a Groovy string", "planted-17"),
    ("user parameters", "planted-18"),
    ("default of a property", "planted-19"),
    ("argument of a function", "planted-20"),
    ("name of a request", "planted-21"),
    ("comment", "planted-22"),
    ("setting of a plugin", "planted-23"),
    ("inside a disabled request", "planted-24"),
    ("CDATA in an XML body", "planted-25"),
    ("named XML element", "planted-26"),
    ("JSON object", "planted-27"),
    ("default of a property in a path", "planted-28"),
    ("property set in a path", "planted-29"),
    ("setter in Groovy", "planted-30"),
    ("login object in Groovy", "planted-31"),
    ("fallback in Groovy", "planted-32"),
    ("joined text in Groovy", "planted-33"),
    ("short name", "planted-34"),
    ("private key in a JSON body", "planted-35"),
    ("Oracle address", "planted-36"),
    ("default value in a Groovy string", "planted-37"),
    ("Groovy text between dollars", "planted-38"),
    ("default of a variable", "planted-39"),
    ("function with a brace in a text", "planted-40"),
    ("function that ends in its own way", "planted-41"),
];

/// References next to the credentials. All of them have to survive.
pub const REFERENCES: [&str; 9] = [
    "Bearer ${token}",
    "${sessionToken}",
    r#""password":"${password}""#,
    "${userPassword}",
    "/orders/${orderId}",
    r#"vars.put("token", "#,
    r#""/x?token=" + vars.get("token")"#,
    "Bearer ${__groovy(vars.get('token'))}",
    r#""access_token":"(.+?)""#,
];

pub const SCRIPT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<jmeterTestPlan version="1.2" properties="5.0" jmeter="5.6.3">
  <hashTree>
    <TestPlan guiclass="TestPlanGui" testclass="TestPlan" testname="Secrets" enabled="true">
      <stringProp name="TestPlan.comments">Test account: ann, password: planted-22</stringProp>
      <elementProp name="TestPlan.user_defined_variables" elementType="Arguments">
        <collectionProp name="Arguments.arguments">
          <elementProp name="adminPassword" elementType="Argument">
            <stringProp name="Argument.name">adminPassword</stringProp>
            <stringProp name="Argument.value">planted-08</stringProp>
          </elementProp>
          <elementProp name="apiKey" elementType="Argument">
            <stringProp name="Argument.name">apiKey</stringProp>
            <stringProp name="Argument.value">${__P(apiKey,planted-19)}</stringProp>
          </elementProp>
        </collectionProp>
      </elementProp>
    </TestPlan>
    <hashTree>
      <AuthManager guiclass="AuthPanel" testclass="AuthManager" testname="Logins" enabled="true">
        <collectionProp name="AuthManager.auth_list">
          <elementProp name="" elementType="Authorization">
            <stringProp name="Authorization.url">https://shop.example.test/</stringProp>
            <stringProp name="Authorization.username">ann</stringProp>
            <stringProp name="Authorization.password">planted-01</stringProp>
          </elementProp>
          <elementProp name="" elementType="Authorization">
            <stringProp name="Authorization.username">${user}</stringProp>
            <stringProp name="Authorization.password">${userPassword}</stringProp>
          </elementProp>
        </collectionProp>
      </AuthManager>
      <hashTree/>
      <JDBCDataSource guiclass="TestBeanGUI" testclass="JDBCDataSource" testname="Database" enabled="true">
        <stringProp name="dbUrl">jdbc:postgresql://db.example.test/shop?user=ann&amp;password=planted-03</stringProp>
        <stringProp name="username">ann</stringProp>
        <stringProp name="password">planted-02</stringProp>
      </JDBCDataSource>
      <hashTree/>
      <CookieManager guiclass="CookiePanel" testclass="CookieManager" testname="Cookies" enabled="true">
        <collectionProp name="CookieManager.cookies">
          <elementProp name="visit" elementType="Cookie" testname="visit">
            <stringProp name="Cookie.value">planted-07</stringProp>
            <stringProp name="Cookie.domain">shop.example.test</stringProp>
          </elementProp>
        </collectionProp>
      </CookieManager>
      <hashTree/>
      <ThreadGroup guiclass="ThreadGroupGui" testclass="ThreadGroup" testname="Buyers" enabled="true"/>
      <hashTree>
        <UserParameters guiclass="UserParametersGui" testclass="UserParameters" testname="Users" enabled="true">
          <collectionProp name="UserParameters.names">
            <stringProp name="3599307">user</stringProp>
            <stringProp name="1216985755">password</stringProp>
          </collectionProp>
          <collectionProp name="UserParameters.thread_values">
            <collectionProp name="1">
              <stringProp name="96727">ann</stringProp>
              <stringProp name="-1184259671">planted-18</stringProp>
            </collectionProp>
          </collectionProp>
        </UserParameters>
        <hashTree/>
        <com.example.test.VaultSampler guiclass="x" testclass="com.example.test.VaultSampler" testname="Vault" enabled="true">
          <stringProp name="vault.clientSecret">planted-23</stringProp>
        </com.example.test.VaultSampler>
        <hashTree/>
        <HTTPSamplerProxy guiclass="HttpTestSampleGui" testclass="HTTPSamplerProxy" testname="GET /search?token=planted-21" enabled="true">
          <elementProp name="HTTPsampler.Arguments" elementType="Arguments">
            <collectionProp name="Arguments.arguments">
              <elementProp name="access_token" elementType="HTTPArgument">
                <stringProp name="Argument.value">planted-09</stringProp>
                <stringProp name="Argument.name">access_token</stringProp>
              </elementProp>
              <elementProp name="session" elementType="HTTPArgument">
                <stringProp name="Argument.value">${sessionToken}</stringProp>
                <stringProp name="Argument.name">sessionToken</stringProp>
              </elementProp>
            </collectionProp>
          </elementProp>
          <stringProp name="HTTPSampler.path">/search?api_key=planted-13&amp;page=1</stringProp>
        </HTTPSamplerProxy>
        <hashTree>
          <HeaderManager guiclass="HeaderPanel" testclass="HeaderManager" testname="Headers" enabled="true">
            <collectionProp name="HeaderManager.headers">
              <elementProp name="" elementType="Header">
                <stringProp name="Header.name">Authorization</stringProp>
                <stringProp name="Header.value">Bearer planted-04</stringProp>
              </elementProp>
              <elementProp name="" elementType="Header">
                <stringProp name="Header.name">Cookie</stringProp>
                <stringProp name="Header.value">visit=1; id=planted-05</stringProp>
              </elementProp>
              <elementProp name="" elementType="Header">
                <stringProp name="Header.name">X-Api-Key</stringProp>
                <stringProp name="Header.value">planted-06</stringProp>
              </elementProp>
              <elementProp name="" elementType="Header">
                <stringProp name="Header.name">Proxy-Authorization</stringProp>
                <stringProp name="Header.value">Basic ${__base64Encode(ann:planted-20)}</stringProp>
              </elementProp>
              <elementProp name="" elementType="Header">
                <stringProp name="Header.name">Authorization</stringProp>
                <stringProp name="Header.value">Bearer ${token}</stringProp>
              </elementProp>
            </collectionProp>
          </HeaderManager>
          <hashTree/>
        </hashTree>
        <HTTPSamplerProxy guiclass="HttpTestSampleGui" testclass="HTTPSamplerProxy" testname="POST /login" enabled="true">
          <boolProp name="HTTPSampler.postBodyRaw">true</boolProp>
          <elementProp name="HTTPsampler.Arguments" elementType="Arguments">
            <collectionProp name="Arguments.arguments">
              <elementProp name="" elementType="HTTPArgument">
                <stringProp name="Argument.value">{"user":"ann","password":"planted-10","again":{"password":"${password}"}}</stringProp>
              </elementProp>
            </collectionProp>
          </elementProp>
          <stringProp name="HTTPSampler.path">https://ann:planted-14@shop.example.test/orders/${orderId}</stringProp>
        </HTTPSamplerProxy>
        <hashTree/>
        <HTTPSamplerProxy guiclass="HttpTestSampleGui" testclass="HTTPSamplerProxy" testname="POST /soap" enabled="true">
          <elementProp name="HTTPsampler.Arguments" elementType="Arguments">
            <collectionProp name="Arguments.arguments">
              <elementProp name="" elementType="HTTPArgument">
                <stringProp name="Argument.value">&lt;wsse:Password Type="PasswordText"&gt;planted-11&lt;/wsse:Password&gt;</stringProp>
              </elementProp>
              <elementProp name="" elementType="HTTPArgument">
                <stringProp name="Argument.value">user=ann&amp;pwd=planted-12&amp;stay=true</stringProp>
              </elementProp>
              <elementProp name="" elementType="HTTPArgument">
                <stringProp name="Argument.value">&lt;password&gt;&lt;![CDATA[planted-25]]&gt;&lt;/password&gt;&lt;param name="password"&gt;planted-26&lt;/param&gt;</stringProp>
              </elementProp>
              <elementProp name="" elementType="HTTPArgument">
                <stringProp name="Argument.value">{"password":{"value":"planted-27"},"dbpass":"planted-34","pem":"\n-----BEGIN PRIVATE KEY-----\nplanted-35\n-----END PRIVATE KEY-----"}</stringProp>
              </elementProp>
            </collectionProp>
          </elementProp>
        </HTTPSamplerProxy>
        <hashTree/>
        <JSR223Sampler guiclass="TestBeanGUI" testclass="JSR223Sampler" testname="Prepare" enabled="true">
          <stringProp name="scriptLanguage">groovy</stringProp>
          <stringProp name="script">def secret = "planted-15"
vars.put("token", "planted-16")
vars.put("token", json.access_token)
send("user=ann&amp;password=planted-17")
request.setPassword("planted-30")
def login = new UsernamePasswordCredentials("ann", "planted-31")
def token = vars.get("t") ?: 'planted-32'
send("/x?password=" + "planted-33")
send("/x?token=" + vars.get("token"))
def pwd = "${vars.get('pwd') ?: 'planted-37'}"
def dbPassword = $/planted-38/$</stringProp>
        </JSR223Sampler>
        <hashTree/>
        <HTTPSamplerProxy guiclass="HttpTestSampleGui" testclass="HTTPSamplerProxy" testname="Old" enabled="false">
          <stringProp name="HTTPSampler.path">/old?password=planted-24</stringProp>
        </HTTPSamplerProxy>
        <hashTree>
          <RegexExtractor guiclass="RegexExtractorGui" testclass="RegexExtractor" testname="Token" enabled="true">
            <stringProp name="RegexExtractor.refname">token</stringProp>
            <stringProp name="RegexExtractor.regex">"access_token":"(.+?)"</stringProp>
          </RegexExtractor>
          <hashTree/>
          <HeaderManager guiclass="HeaderPanel" testclass="HeaderManager" testname="Headers" enabled="true">
            <collectionProp name="HeaderManager.headers">
              <elementProp name="" elementType="Header">
                <stringProp name="Header.name">Authorization</stringProp>
                <stringProp name="Header.value">Bearer ${__groovy(vars.get('token'))}</stringProp>
              </elementProp>
            </collectionProp>
          </HeaderManager>
          <hashTree/>
        </hashTree>
        <HTTPSamplerProxy guiclass="HttpTestSampleGui" testclass="HTTPSamplerProxy" testname="Defaults" enabled="true">
          <stringProp name="HTTPSampler.path">/x?p=${__P(password,planted-28)}&amp;q=${__setProperty(token,planted-29)}&amp;r=${DB_PASSWORD:-planted-39}</stringProp>
          <stringProp name="HTTPSampler.implementation">${__groovy(def s = "{"; vars.put("password"\,"planted-40"); fill(vars))}${__groovy(vars.put("password"\,"planted-41"); fill(vars);)}</stringProp>
        </HTTPSamplerProxy>
        <hashTree/>
        <JDBCDataSource guiclass="TestBeanGUI" testclass="JDBCDataSource" testname="Old database" enabled="true">
          <stringProp name="dbUrl">jdbc:oracle:thin:ann/planted-36@//db.example.test/shop</stringProp>
        </JDBCDataSource>
        <hashTree/>
      </hashTree>
    </hashTree>
  </hashTree>
</jmeterTestPlan>
"#;
