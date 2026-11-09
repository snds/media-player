# Admin console card-sort kit

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Kit only: the card sort hasn't run, and it can't run until Sean recruits admins. Ticket: [SRV-140](../../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team). Written 2026-11-04._

## Answer first

This kit lets anyone run the card sort that SRV-140 needs.
**It hasn't been run, so SRV-140 is not met.** The ticket needs 6 real admins, and none have been recruited.
Nobody should stand in for them, and that includes Claude. Simulated answers aren't evidence.

**Who must act:** Sean decides where to recruit, and sends any messages. A session takes about 30 minutes per person.

**Note on sample size.** The ticket says 6. Nielsen Norman Group [recommends 15 for card sorting](https://www.nngroup.com/articles/card-sorting-how-many-users-to-test/), since 5 gives only about 0.75 correlation with final results and 15 about 0.90.
So 6 can show strong problems, but it can't prove the structure.
**Draft, awaits Sean:** Keep 6 as a small first round? **Recommendation:** yes. Treat it as a direction check, then rely on the prototype tests in [SRV-141–146](../../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team).

## 1. What we want to learn

1. Do admins group tasks the way [our map](manage-and-setup.md#1-map) does?
2. Which tasks have no obvious home?
3. Which words confuse people ("Video conversion", "Transcoding", "Remote access", "Devices")?
4. Do technical and non-technical admins differ?

## 2. Method

- **Type:** open sort. People make and name their own groups. It suits a first check of a new map.
- **Format:** remote or in person; video call with a shared board, or paper cards.
- **Tool:** any shared board or spreadsheet works. No paid tool is needed. A specialist tool would be Sean's call.
- **Length:** 30 minutes: 5 intro, 20 sort, 5 questions.
- **Recording:** notes by default. Record only with clear consent, and keep the recording private.
- **Optional second step:** after analysis, 6 others do a closed sort into our seven areas, as a check.

## 3. Participants

**Six people who run a media server for a household**, and who don't work on this project.

| Slot | Who | Maps to |
|---|---|---|
| 3 | Family admins who run Plex or Jellyfin, and aren't IT professionals | [P2](../../docs/01-user-roles-and-personas.md) |
| 2 | Enthusiast or technical self-hosters: Docker, NAS, reverse proxy | P1, P5 |
| 1 | Someone who curates a library for others, or has a child profile set up | P5, P8 |

### Screener

1. Do you run a media server that other people use? (Yes continues.)
2. Which one? (Any. Note it.)
3. How many people use it? (2 or more preferred.)
4. In the past month, did you fix a problem with it or add a user? (Yes preferred.)
5. Do you work in software or IT? (Note it, for the balance above.)
6. Can you join a 30-minute call? (Yes continues.)

Ask for no more personal data than this. Delete contact details after the study.

**Where to recruit (Sean's choice, Sean sends):** friends and family who self-host, then communities such as r/selfhosted or the Jellyfin forum. Check each community's rules first. Any thank-you gift needs funds, so a thank-you note may have to do ([DR-48](../../product/00-product-plan.md#120-decision-log)).

### Recruiting message (draft, not sent)

> I'm designing the admin screens for a new self-hosted media server. Nothing is built yet.
> If you run Plex, Jellyfin or similar for your household, could you spare 30 minutes on a call?
> You'd sort some cards into groups that make sense to you. There are no wrong answers, and I won't ask for anything about your library.

## 4. Script

**Intro (read aloud):**

> Thanks for helping. We're testing our ideas, not you.
> Each card is something you might do with a media server.
> Please put them into groups that make sense to you, then name each group.
> Make as many groups as you like. If a card doesn't fit, or you don't understand it, put it in a pile called "Not sure".
> Please think aloud as you go.

**During:** don't explain cards. If asked, say: "What do you think it means?"

**After:**
1. Which cards were hardest to place?
2. Were any words unfamiliar?
3. Which of these jobs do you do most often?
4. Is anything you do missing from these cards?
5. Would you do any of these on your phone?

## 5. Cards

38 cards. Each starts with a verb and avoids the names of our areas, so the wording doesn't steer the groups.
Shuffle them for each person.

| # | Card | Our area |
|---|---|---|
| 1 | See if anything needs attention | Overview |
| 2 | See how much disk space is left | Overview |
| 3 | Add a folder of films | Libraries |
| 4 | Watch a scan's progress | Libraries |
| 5 | Fix a film that matched the wrong title | Libraries |
| 6 | Stop a rescan from undoing your edits | Libraries |
| 7 | Edit the genre on 50 shows at once | Libraries |
| 8 | Change an anime's episode order | Libraries |
| 9 | Build a collection | Libraries |
| 10 | Choose a poster for a title | Libraries |
| 11 | Approve what someone asked to add | Libraries |
| 12 | Add a family member | People |
| 13 | Set up a child's profile and bedtime | People |
| 14 | Limit how many streams someone can run | People |
| 15 | Invite a friend with a link | People |
| 16 | Cancel an invite | People |
| 17 | Allow a new TV to connect | People |
| 18 | Remove a lost phone | People |
| 19 | Create a key for another app to use | People |
| 20 | See who's watching right now | Playback |
| 21 | Find out why someone's film kept stopping | Playback |
| 22 | See what someone watched last week | Playback |
| 23 | Check that your graphics card is being used | Playback |
| 24 | Cap the quality for people away from home | Playback |
| 25 | Check that friends can reach your server | Remote access |
| 26 | Test your upload speed | Remote access |
| 27 | Use your own web address for the server | Remote access |
| 28 | Stop using our relay | Remote access |
| 29 | Add a subtitle plugin | Plugins |
| 30 | See what a plugin is allowed to do | Plugins |
| 31 | Rename the server | Server |
| 32 | Install an update | Server |
| 33 | Add your own TMDB key | Server |
| 34 | Schedule a backup | Server |
| 35 | Print your recovery key | Server |
| 36 | Bring over your Plex library | Server |
| 37 | See who changed a setting | Server |
| 38 | See what this server sends to the internet | Server |

Hide the "Our area" column from participants. Print or copy only the Card column.

**Also check:** log files and support bundles were left off to keep the time down. Add them if the first pilot finishes early.

## 6. Analysis

1. **Build a similarity table:** for each pair of cards, count how many of the 6 people put them together.
2. **Mark strong pairs:** 5 or 6 of 6. Mark weak ones at 2 or fewer.
3. **List group names** people used, word for word.
4. **Compare with the map.** For each card, record whether most people's group matches our area.
5. **Note words** that went to "Not sure" more than once.
6. **Split by slot** (non-technical against technical), but only as a hint, because the numbers are small.

**What counts as pass (proposed, Draft, awaits Sean):**
- At least 4 of 6 people place each of the 38 cards with its neighbours from our map, for at least 30 of 38 cards.
- Any card under that gets a named change, or a reason for leaving it.

These thresholds are my suggestion, not an industry standard.

## 7. Report template

```
Date(s), facilitator:
Participants (no names): slot, server used, technical yes/no
Cards agreed with map: __ of 38
Cards with no clear home:
Group names people used:
Words that confused people:
Changes to the map:
Next step: prototype tests in SRV-141 onward
```

Save the report as `experience/ia/admin-card-sort-results.md`, without personal details.

## 8. Before the first session

- [ ] Sean accepts or changes the sample size and pass rule.
- [ ] Sean chooses where to recruit.
- [ ] Six people confirmed.
- [ ] A one-person pilot run, with cards fixed afterward.
- [ ] Notes template ready.
