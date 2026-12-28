# JTLs written by JMeter

`structure.jmx` and `included.jmx` are made up. JMeter 5.6.3 ran them against a small local server through its proxy setting, so nothing was sent anywhere:

| File | JMeter setting |
|---|---|
| `structure.jtl` | Its defaults |
| `structure-xml.jtl` | `jmeter.save.saveservice.output_format=xml` |
| `structure-no-subresults.jtl` | `jmeter.save.saveservice.subresults=false` |

`dependencies.jmx` is made up too, and `dependencies.jtl` is what JMeter wrote with its defaults. The path of a source says in which iterations it fails (`even`, `odd`, `never`, or `second` for the second thread). Every other request answers 401 when a value it sends doesn't start with `val`, and names end with the iteration. So JMeter itself shows who needs whom.

They are never edited by hand: they check that our idea of a JTL is JMeter's. Before a new one is committed, search it for this machine's name, the user name and local paths.
