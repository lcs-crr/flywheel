# Standard zones come in three ready-made choices

A rider can apply one of the standard zones in Preferences: the six-, seven- or eight-zone choice. Each zone is then an ordinary FTP-relative power zone: the rider can edit, rename, add and remove zones, and the composer offers them as targets. Applying a choice replaces the rider's current power zones, and Preferences asks for confirmation first when the list is not empty. A choice is a starting point, not a live binding: FTP changes rescale the zones because they are percentages, and later edits belong to the rider.

| | 6 zones | 7 zones | 8 zones |
|---|---|---|---|
| Active recovery | 1–55% | 1–55% | 1–55% |
| Endurance | 56–75% | 56–75% | 56–75% |
| Tempo | 76–90% | 76–90% | 76–87% |
| Sweet spot | — | — | 88–94% |
| Lactate threshold | 91–105% | 91–105% | 95–105% |
| VO2 max | 106–120% | 106–120% | 106–120% |
| Anaerobic capacity | 121–150% | 121–150% | 121–150% |
| Neuromuscular power | — | 151–300% | 151–300% |

Each choice is valid and ordered, starts at 1% of FTP, is contiguous, and ends at 150% for six zones or at the app's maximum of 300% for seven and eight zones.

## Considered Options

- Append the zones that the rider's list is missing. This was the earlier idea, but the choices are alternatives rather than nested, so appending would leave overlapping zones or duplicate names.
- Auto-calculate the zones from FTP in watts. The zones are already percentages of FTP, so they rescale by themselves when FTP changes; a watt calculation would make them go stale.
- Name each choice and assign it to rider profiles. Flywheel has one rider and one global FTP, so there are no profiles and nothing that a name would distinguish.
- Colour-code the zones. A colour would be another field to store and edit without changing how a step rides.
- Ship a single choice, such as the seven-zone convention. Riders use different conventions, and the three choices cover the common ones without new machinery.

## Consequences

- The eight-zone choice is not the seven-zone choice with a zone appended: it narrows Tempo to 76–87% and inserts Sweet spot at 88–94%. Seven is the six-zone choice plus Neuromuscular power at 151–300%.
- A zone target sends its midpoint in ERG mode, as any power range does. The 151–300% Neuromuscular power zone therefore has a midpoint of 226% of FTP, so a steady step that targets it asks for a very high sustained power. That zone suits short efforts, and a rider who wants a lower effort can target a narrower range or edit the zones.
- There is no auto-calculate step.
- The zones carry only a name and two bounds. There are no colours, no named choices and no profile assignments.
- The applied zones are saved through the existing settings path, so they survive a relaunch and reach an open composer as target choices.
- `GLOSSARY.md` defines **Standard zones** and **Power zone**.
