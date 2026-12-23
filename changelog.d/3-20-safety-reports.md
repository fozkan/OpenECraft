- **Report definitions over safety functions and rule checks:** a report definition can have the
  subsystems of the safety functions, each function closing with a row of its own
  (`"root": "safety"`), or the rules of the active rule sets (`"rule_check"`) as its rows; they give
  the rows of the safety functions and the verification, which run from shipped definitions now
  (roadmap 3.20). Both reports are computed again only when what they read changes.
