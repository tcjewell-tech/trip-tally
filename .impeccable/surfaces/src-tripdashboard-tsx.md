---
version: 1
slug: "src-tripdashboard-tsx"
primary_target: "src/TripDashboard.tsx"
related_targets: ["src/TripsHome.tsx","src/NewTripModal.tsx","src/ExportModal.tsx"]
---

# Trip Dashboard and the screens around it

Scope: every TripTally screen (Trips Home, Trip Dashboard, the trip form, Export & Bundle). Mode: Operate.

Audience and job: a federal or DoD traveler at a desk after the trip, in one long sitting, checking each receipt beside its line items, then exporting. Coworkers will use it too, so a first-time user must see what to do next.

Constraints: fonts Windows ships (no font files); light and dark follow the system; WCAG AA in both; status never by color alone; standard controls; every value in `src/theme/tokens.css`; the receipt itself is never covered.

Chosen direction: File Copy (owner, 2026-12-03, picked from four sketches). Memorable moment: the status stamp.

Unresolved: none.

## Direction contract

THESIS: TripTally is the paperwork done right: every receipt is filed and stamped, and the split between the card and the traveler is two colored copies of one form. It refuses the expense-app arrangement of white cards on gray with one blue accent.

OWN-WORLD: A carbon-ink header band, a manila Receipt Queue, bond-white work areas on a steel-gray desk, canary and pink copy tints for the GTCC and Personal splits, and stamp inks (green, amber-brown, red, stamp-pad violet). Franklin Gothic Medium for what is printed on the form (titles, labels, stamps: caps, tracked), Consolas for what is typed onto it (values, figures), Segoe UI for what the app says. Two-pixel corners, hairlines, fields as form blocks with the label inside the box. Dark mode is the carbon sheet: blue-black grounds, the same inks lightened.

STORY: The traveler sees which receipts still need a look (the stamp), why (the flag, in words), and what the card and they are owed (the two copies), verifies each receipt beside its lines, then exports.

FIRST VIEWPORT: Trip Dashboard at 1440 by 900. Ink band on top: back button, trip name at 22px, dates, three outlined buttons, sync status. Summary row: JTR/FTR switch, Reimbursable, then GTCC Split on canary beside Personal Split on pink over a bar drawn to their exact ratio, M&IE Allowance, flag count. Compliance Flags, each led by a stamp. Three panes: manila queue of stamped rows with the selected row as a white sheet; the receipt on the desk ground with its status stamped large in the viewer header; line items in form blocks with Mark Verified, the one solid ink button, pinned bottom right. Signature interaction: the rubber stamp, whose outline says the state without color (double Verified, dashed Needs Review, dotted Pending, heavy Unallowable) and which lands with one short press.

FORM: office copies and rubber stamps, position 6 of 7 on the grounded list; seed:d0adc8d5d14314d2

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
