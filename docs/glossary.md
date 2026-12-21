# Glossary

Code, scenarios and the dashboard use these words with exactly these meanings.

| Term | Meaning |
|---|---|
| **Device** | A physical or simulated thing, such as a light or a button |
| **Capability** | What it can do or report: `OnOff`, `Brightness` |
| **State** | Last known value of a capability, with its timestamp |
| **Command** | A request to change something; it may fail |
| **Event** | A fact that already happened, such as "light turned on" or "button pressed twice" |
| **Automation** | Trigger + conditions + actions |
| **Trigger** | What starts an automation, such as a button getting a double press |
| **Action** | A command an automation sends, such as "turn on Kitchen" |
| **Integration** | Translator to an outside system |

State is always *confirmed* by the device. Sending a command never changes state by itself.
