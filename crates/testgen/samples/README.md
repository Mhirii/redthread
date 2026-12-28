# JTLs written by JMeter

`structure.jmx` and `included.jmx` are made up. JMeter 5.6.3 ran them against a small local server through its proxy setting, so nothing was sent anywhere:

| File | JMeter setting |
|---|---|
| `structure.jtl` | Its defaults |
| `structure-xml.jtl` | `jmeter.save.saveservice.output_format=xml` |
| `structure-no-subresults.jtl` | `jmeter.save.saveservice.subresults=false` |

They are never edited by hand: they check that our idea of a JTL is JMeter's. Before a new one is committed, search it for this machine's name, the user name and local paths.
