# Glossary

Code, scenarios and the dashboard use these words with exactly these meanings.

| Term | Meaning |
|---|---|
| **Device** | A physical or simulated thing, such as a door sensor |
| **Capability** | What it can do or report: `OnOff`, `Contact`, `Temperature` |
| **State** | Last known value of a capability, with its timestamp |
| **Command** | A request to change something; it may fail |
| **Event** | A fact that already happened, such as "door opened" |
| **Automation** | Trigger + conditions + actions |
| **Integration** | Translator to an outside system |

State is always *confirmed* by the device. Sending a command never changes state by itself.
