//! Writes the script as JMeter 5.6 saves it: each element is followed by its `hashTree`.

use std::io;

use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesText, Event};

use crate::script::{
    AUTHORIZATION, DATA_SETS, Extract, HOST, Http, Kind, Sampler, Step, THINK_BASE, THINK_RANGE,
    ThreadGroup,
};

type Xml = Writer<Vec<u8>>;

pub(crate) fn write(groups: &[ThreadGroup]) -> io::Result<Vec<u8>> {
    let mut xml = Writer::new_with_indent(Vec::new(), ' ', 2);
    xml.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))?;
    xml.create_element("jmeterTestPlan")
        .with_attributes([
            ("version", "1.2"),
            ("properties", "5.0"),
            ("jmeter", "5.6.3"),
        ])
        .write_inner_content(|xml| tree(xml, |xml| test_plan(xml, groups)))?;
    let mut bytes = xml.into_inner();
    bytes.push(b'\n');
    Ok(bytes)
}

fn tree(xml: &mut Xml, content: impl FnOnce(&mut Xml) -> io::Result<()>) -> io::Result<()> {
    xml.create_element("hashTree")
        .write_inner_content(content)?;
    Ok(())
}

fn leaf(xml: &mut Xml) -> io::Result<()> {
    xml.create_element("hashTree").write_empty()?;
    Ok(())
}

fn element(
    xml: &mut Xml,
    tag: &str,
    gui: &str,
    name: &str,
    enabled: bool,
    content: impl FnOnce(&mut Xml) -> io::Result<()>,
) -> io::Result<()> {
    xml.create_element(tag)
        .with_attributes([
            ("guiclass", gui),
            ("testclass", tag),
            ("testname", name),
            ("enabled", if enabled { "true" } else { "false" }),
        ])
        .write_inner_content(content)?;
    Ok(())
}

fn prop(xml: &mut Xml, kind: &str, name: &str, value: &str) -> io::Result<()> {
    xml.create_element(kind)
        .with_attribute(("name", name))
        .write_text_content(BytesText::new(value))?;
    Ok(())
}

fn string(xml: &mut Xml, name: &str, value: &str) -> io::Result<()> {
    prop(xml, "stringProp", name, value)
}

fn boolean(xml: &mut Xml, name: &str, value: bool) -> io::Result<()> {
    prop(xml, "boolProp", name, if value { "true" } else { "false" })
}

fn collection(
    xml: &mut Xml,
    name: &str,
    content: impl FnOnce(&mut Xml) -> io::Result<()>,
) -> io::Result<()> {
    xml.create_element("collectionProp")
        .with_attribute(("name", name))
        .write_inner_content(content)?;
    Ok(())
}

fn item(
    xml: &mut Xml,
    name: &str,
    element_type: &str,
    content: impl FnOnce(&mut Xml) -> io::Result<()>,
) -> io::Result<()> {
    xml.create_element("elementProp")
        .with_attributes([("name", name), ("elementType", element_type)])
        .write_inner_content(content)?;
    Ok(())
}

/// The empty or filled argument table that the test plan and each HTTP sampler embed.
fn arguments(
    xml: &mut Xml,
    name: &str,
    gui: &str,
    content: impl FnOnce(&mut Xml) -> io::Result<()>,
) -> io::Result<()> {
    xml.create_element("elementProp")
        .with_attributes([
            ("name", name),
            ("elementType", "Arguments"),
            ("guiclass", gui),
            ("testclass", "Arguments"),
            ("testname", "User Defined Variables"),
            ("enabled", "true"),
        ])
        .write_inner_content(|xml| collection(xml, "Arguments.arguments", content))?;
    Ok(())
}

fn test_plan(xml: &mut Xml, groups: &[ThreadGroup]) -> io::Result<()> {
    let name = "Shop <load> & \"checkout\" test";
    element(xml, "TestPlan", "TestPlanGui", name, true, |xml| {
        string(xml, "TestPlan.comments", "")?;
        boolean(xml, "TestPlan.functional_mode", false)?;
        boolean(xml, "TestPlan.tearDown_on_shutdown", true)?;
        boolean(xml, "TestPlan.serialize_threadgroups", false)?;
        arguments(
            xml,
            "TestPlan.user_defined_variables",
            "ArgumentsPanel",
            |_| Ok(()),
        )?;
        string(xml, "TestPlan.user_define_classpath", "")
    })?;
    tree(xml, |xml| {
        variables(xml)?;
        data_sets(xml)?;
        think_timer(xml)?;
        for group in groups {
            thread_group(xml, group)?;
        }
        Ok(())
    })
}

fn variables(xml: &mut Xml) -> io::Result<()> {
    let think = THINK_BASE.as_millis().to_string();
    let name = "User Defined Variables";
    element(xml, "Arguments", "ArgumentsPanel", name, true, |xml| {
        collection(xml, "Arguments.arguments", |xml| {
            for (name, value) in [("host", HOST), ("thinkTime", think.as_str())] {
                item(xml, name, "Argument", |xml| {
                    string(xml, "Argument.name", name)?;
                    string(xml, "Argument.value", value)?;
                    string(xml, "Argument.metadata", "=")
                })?;
            }
            Ok(())
        })
    })?;
    leaf(xml)
}

fn data_sets(xml: &mut Xml) -> io::Result<()> {
    for set in DATA_SETS {
        element(xml, "CSVDataSet", "TestBeanGUI", set.name, true, |xml| {
            string(xml, "delimiter", ",")?;
            string(xml, "fileEncoding", "UTF-8")?;
            string(xml, "filename", &format!("{}.csv", set.name))?;
            boolean(xml, "ignoreFirstLine", true)?;
            boolean(xml, "quotedData", false)?;
            boolean(xml, "recycle", true)?;
            string(xml, "shareMode", "shareMode.all")?;
            boolean(xml, "stopThread", false)?;
            string(xml, "variableNames", set.variables)
        })?;
        leaf(xml)?;
    }
    Ok(())
}

fn think_timer(xml: &mut Xml) -> io::Result<()> {
    let (tag, gui) = ("UniformRandomTimer", "UniformRandomTimerGui");
    element(xml, tag, gui, "Think time", true, |xml| {
        string(xml, "ConstantTimer.delay", "${thinkTime}")?;
        string(
            xml,
            "RandomTimer.range",
            &THINK_RANGE.as_millis().to_string(),
        )
    })?;
    leaf(xml)
}

fn thread_group(xml: &mut Xml, group: &ThreadGroup) -> io::Result<()> {
    let tag = "ThreadGroup";
    element(xml, tag, "ThreadGroupGui", group.name, true, |xml| {
        let on_error = if group.next_loop {
            "startnextloop"
        } else {
            "continue"
        };
        string(xml, "ThreadGroup.on_sample_error", on_error)?;
        xml.create_element("elementProp")
            .with_attributes([
                ("name", "ThreadGroup.main_controller"),
                ("elementType", "LoopController"),
                ("guiclass", "LoopControlPanel"),
                ("testclass", "LoopController"),
                ("testname", "Loop Controller"),
                ("enabled", "true"),
            ])
            .write_inner_content(|xml| {
                boolean(xml, "LoopController.continue_forever", false)?;
                prop(xml, "intProp", "LoopController.loops", "-1")
            })?;
        string(xml, "ThreadGroup.num_threads", &group.threads.to_string())?;
        string(
            xml,
            "ThreadGroup.ramp_time",
            &group.ramp_up.as_secs().to_string(),
        )?;
        boolean(xml, "ThreadGroup.scheduler", true)?;
        string(
            xml,
            "ThreadGroup.duration",
            &group.duration.as_secs().to_string(),
        )?;
        let delay = match group.delay.as_secs() {
            0 => String::new(),
            seconds => seconds.to_string(),
        };
        string(xml, "ThreadGroup.delay", &delay)?;
        boolean(xml, "ThreadGroup.same_user_on_next_iteration", true)
    })?;
    tree(xml, |xml| {
        for step in &group.steps {
            match step {
                Step::Sampler(one) => sampler(xml, one)?,
                Step::Transaction {
                    name,
                    parent_sample,
                    samplers,
                } => transaction(xml, name, *parent_sample, samplers)?,
            }
        }
        Ok(())
    })
}

fn transaction(
    xml: &mut Xml,
    name: &str,
    parent_sample: bool,
    samplers: &[Sampler],
) -> io::Result<()> {
    let (tag, gui) = ("TransactionController", "TransactionControllerGui");
    element(xml, tag, gui, name, true, |xml| {
        boolean(xml, "TransactionController.includeTimers", false)?;
        boolean(xml, "TransactionController.parent", parent_sample)
    })?;
    tree(xml, |xml| {
        samplers.iter().try_for_each(|one| sampler(xml, one))
    })
}

fn sampler(xml: &mut Xml, one: &Sampler) -> io::Result<()> {
    match &one.kind {
        Kind::Groovy { script, .. } => {
            let (tag, gui) = ("JSR223Sampler", "TestBeanGUI");
            element(xml, tag, gui, one.name, one.enabled, |xml| {
                string(xml, "scriptLanguage", "groovy")?;
                string(xml, "parameters", "")?;
                string(xml, "filename", "")?;
                string(xml, "cacheKey", "true")?;
                string(xml, "script", script)
            })?;
            leaf(xml)
        }
        Kind::Http(http) => http_sampler(xml, one, http),
    }
}

fn http_sampler(xml: &mut Xml, one: &Sampler, http: &Http) -> io::Result<()> {
    let (tag, gui) = ("HTTPSamplerProxy", "HttpTestSampleGui");
    element(xml, tag, gui, one.name, one.enabled, |xml| {
        if http.body.is_some() {
            boolean(xml, "HTTPSampler.postBodyRaw", true)?;
        }
        arguments(xml, "HTTPsampler.Arguments", "HTTPArgumentsPanel", |xml| {
            let Some(body) = http.body else {
                return Ok(());
            };
            item(xml, "", "HTTPArgument", |xml| {
                boolean(xml, "HTTPArgument.always_encode", false)?;
                string(xml, "Argument.value", body)?;
                string(xml, "Argument.metadata", "=")
            })
        })?;
        string(xml, "HTTPSampler.domain", "${host}")?;
        string(xml, "HTTPSampler.protocol", "https")?;
        string(xml, "HTTPSampler.path", http.path)?;
        string(xml, "HTTPSampler.method", http.method)?;
        boolean(xml, "HTTPSampler.follow_redirects", true)?;
        boolean(xml, "HTTPSampler.use_keepalive", true)
    })?;

    let mut headers = Vec::new();
    if http.body.is_some() {
        headers.push(("Content-Type", "application/json"));
    }
    if http.auth {
        headers.push(("Authorization", AUTHORIZATION));
    }
    if headers.is_empty() && http.extract.is_none() {
        return leaf(xml);
    }
    tree(xml, |xml| {
        if !headers.is_empty() {
            header_manager(xml, &headers)?;
        }
        match &http.extract {
            Some(extract) => extractor(xml, extract),
            None => Ok(()),
        }
    })
}

fn header_manager(xml: &mut Xml, headers: &[(&str, &str)]) -> io::Result<()> {
    let name = "HTTP Header Manager";
    element(xml, "HeaderManager", "HeaderPanel", name, true, |xml| {
        collection(xml, "HeaderManager.headers", |xml| {
            for (name, value) in headers {
                item(xml, "", "Header", |xml| {
                    string(xml, "Header.name", name)?;
                    string(xml, "Header.value", value)
                })?;
            }
            Ok(())
        })
    })?;
    leaf(xml)
}

fn extractor(xml: &mut Xml, extract: &Extract) -> io::Result<()> {
    let name = format!("Extract {}", extract.variable());
    match extract {
        Extract::Json { variable, path } => {
            let (tag, gui) = ("JSONPostProcessor", "JSONPostProcessorGui");
            element(xml, tag, gui, &name, true, |xml| {
                string(xml, "JSONPostProcessor.referenceNames", variable)?;
                string(xml, "JSONPostProcessor.jsonPathExprs", path)?;
                string(xml, "JSONPostProcessor.match_numbers", "1")?;
                string(
                    xml,
                    "JSONPostProcessor.defaultValues",
                    crate::script::NOT_FOUND,
                )
            })?;
        }
        Extract::Hidden { script, .. } => {
            let (tag, gui) = ("JSR223PostProcessor", "TestBeanGUI");
            element(xml, tag, gui, "Keep the answer", true, |xml| {
                string(xml, "scriptLanguage", "groovy")?;
                string(xml, "cacheKey", "true")?;
                string(xml, "script", script)
            })?;
        }
        Extract::Regex {
            variable,
            regex,
            keeps_old,
        } => {
            let default = if *keeps_old {
                ""
            } else {
                crate::script::NOT_FOUND
            };
            let (tag, gui) = ("RegexExtractor", "RegexExtractorGui");
            element(xml, tag, gui, &name, true, |xml| {
                string(xml, "RegexExtractor.useHeaders", "false")?;
                string(xml, "RegexExtractor.refname", variable)?;
                string(xml, "RegexExtractor.regex", regex)?;
                string(xml, "RegexExtractor.template", "$1$")?;
                string(xml, "RegexExtractor.default", default)?;
                string(xml, "RegexExtractor.match_number", "1")
            })?;
        }
    }
    leaf(xml)
}
