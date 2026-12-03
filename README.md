<p align="center">
  <img src="src/data/sect-forge.png" alt="Sect Forge lotus emblem" width="88">
</p>

<h1 align="center">Sect Forge</h1>

<p align="center"><strong>Create a playable faction for Total War: THREE KINGDOMS.</strong></p>

<p align="center">
  Windows desktop editor &nbsp;·&nbsp; 190 CE &nbsp;·&nbsp; Romance and Records &nbsp;·&nbsp; Vanilla, TROM 5.2, and 190 Expanded
</p>

<p align="center">
  <a href="https://github.com/Borderliner/sect-forge/releases/latest"><strong>Download for Windows</strong></a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick start</a> &nbsp;·&nbsp;
  <a href="#screenshots">Screenshots</a> &nbsp;·&nbsp;
  <a href="#play-a-sect-cult-or-warlord">Campaigns</a> &nbsp;·&nbsp;
  <a href="#build-from-source">Build from source</a> &nbsp;·&nbsp;
  <a href="#versioning">Versioning</a>
</p>

<table align="center">
  <tr>
    <td align="center"><strong>88</strong><br>Starting settlements</td>
    <td align="center"><strong>122</strong><br>Vanilla starting traits</td>
    <td align="center"><strong>24</strong><br>Warlord playstyles</td>
  </tr>
</table>

![Sect Forge faction editor with custom colours, campaign rules, and a founder preview](docs/media/faction-identity.jpg)

## Quick start

1. **Set your identity.** Download `sect-forge.exe` from the [latest release](https://github.com/Borderliner/sect-forge/releases/latest) and launch it. Sect Forge finds your Steam installation and Workshop packs. Use **Game folder…** to point it at another installation. Choose **Vanilla**, **TROM**, or **190 Expanded** at the top of **Identity**. Pick a **Sect**, **Cult**, or **Warlord** playstyle, then name your faction and choose its colours. Switching previews equipment removals and any selections that need attention. If the starting city is unavailable, choose its replacement before applying the switch.
2. **Fill the founder's seat.** On **Identity** or **Roster**, select **Create founder**, **Choose from library**, or **Copy historical character**. **Create founder** and **Copy historical character** open the character sheet so you can edit the new founder's identity, portrait, attributes, career, traits, and equipment. A founder chosen from the library opens read-only; edit them in the **Officer Library**. Click **Choose founder** to seat them and add them to the library, or **Cancel** to leave the seat empty. A historical copy uses the selected campaign and Romance or Records loadout. The original character keeps their place in the campaign.
   Use **Roster** and **Relationships** in the sidebar to set up your court and starting ties.
3. **Pick a settlement.** Choose a marker on the 190 CE map or search by name, owner, or settlement type. Use the mouse wheel or the **+** and **−** buttons to zoom. Warlord portraits, settlement markers, and their names grow with the map. Click the zoom percentage to return to 100%.
4. **Export the pack.** Open **Review & export**, check the filename and campaign rules, and click **Export mod pack**. The default folder is `%LOCALAPPDATA%\SectForge\mods`. Enable the exported pack in your mod manager and start a fresh 190 CE campaign. **Save project…** stores your editable choices as JSON.

Sect Forge remembers the last folder where you opened or saved a project, separately from the pack export folder. Both can be mapped drives or Windows network shares.

| Editor | What you can customize |
| --- | --- |
| **Identity** | Choose both faction colours from clickable swatches or enter their hex codes. |
| **Founder** | Set the founder’s name, class, age (18–80), and five base attributes in **Personal details**. For founders and starting officers, each field shows its class default beside the editable value, including after an override. Browse playable male and female artwork in **Portrait**. |
| **Career** | Search the selected campaign’s backgrounds by name, attribute, or bonus for your founder or any starting officer. Hover over the selected background at the top to see its effects. Try **reduced faction-wide army upkeep** to find careers such as Zhou Yu’s *Melodic Strategist*. Its −10% retinue upkeep applies faction-wide when serving as minister. Pick **Army upkeep (all units)** under **Stat or effect** to exclude discounts limited to specific troops. You can also filter by scope and by increases or decreases. **Lowest matching value** puts the largest reductions first. **Highest matching value** puts the largest increases first. |
| **Skill tree** | Choose a class or historical preset such as Zhao Yun or Liu Bei for a founder or custom starting officer. Select a node to see its prerequisites and search for a replacement. Sect Forge checks the slot’s unlock path, rank, starting points, and duplicate skills. Swaps keep the node’s position and links. Romance and Records can use different trees. |
| **Military** | On the officer sheet, open **Military** to inspect the class retinue. Choose **Edit** to select up to six units. |
| **Starting attributes** | See live totals for Authority, Expertise, Resolve, Instinct, and Cunning while editing a founder or officer. Switch between Romance and Records or open **Show breakdown** to see the base, class and starting skills, career, traits, equipped items, and active set bonuses. If the game will roll an officer’s traits, the editor shows the known subtotal until you choose them. |
| **Starting officers** | Bring up to 99 custom and historical officers to your court on turn one. In **Roster**, choose **Recruit historical** to search the selected campaign by name, faction, or class. Living generals transfer with their existing equipment and history. Absent and deceased characters, including Empress He and later-born generals such as Jiang Wei, can be summoned as adults. Turn on **Start underage recruits as adults** to have selected children serve at age 18 from the opening turn. In the **Officer Library**, choose **Create officer** to design someone from scratch with a portrait, career, attributes, traits and equipment. |
| **Historical templates** | In **Roster → Officer Library**, choose **Copy historical** to make an editable officer with a new name. Choose Romance or Records for the opening loadout. Sect Forge copies the portrait, class, rank, attributes, career, traits and equipment, and both modes’ skill trees. On turn one, copies of active officers can keep the original’s unspent skill points when they keep the original rank and skill preset. Copies keep the original’s personal armour permission and authored trait combinations when the selected campaign supports them. Sect Forge lists any gear and traits it skips. Characters absent in 190 use their generation templates. Both characters can appear in the campaign. |
| **Officer library** | Every founder and officer is an Officer Library character. Create and edit characters in **Roster → Officer Library**. Edits are saved to the library as you make them, and every project that uses the character picks them up when it opens. Roster sheets open read-only. Choose **Edit** to change an officer, then save to the linked officer or create a separate library copy. Add a library character to the court or make one the founder. **Make founder** moves the previous founder into the court and preserves project relationships. Importing a new founder requires a free court slot for the previous founder. A character in the open project’s Roster can’t be deleted from the library. Legacy library revisions are grouped by name and gender and archived under `officers/archive` in the Sect Forge data folder. |
| **Relationships** | Choose Friends, Oathsworn, Rivals, or Nemeses between the founder, starting officers, and historical characters. Your choice replaces the pair’s starting social history on turn one of a new campaign. Later events can change the bond. You can also add a spouse or assign parents and children. Assign a shared parent to create siblings. Set a custom officer’s age from **Roster** before assigning parentage. |
| **Traits** | Choose up to three starting traits for each founder or officer, including one physical trait. The selected campaign supplies their names, icons, effects, class eligibility, and conflicts. Search for *Committed* or filter the List and Grid views by element, Good, or Bad. |
| **Equipment** | All five slots stay pinned while you browse. Hover over an equipped item to see its stats. Select a slot to open its details or restore its campaign default. The weapon slot lists the types your founder’s or officer’s class can equip in the selected campaign. Unique armours that supply a 3D outfit show a note, including any gender or mode restrictions on that appearance. Filter by weapon type, class, game mode, rarity, or binding. **Can equip** shows items available to that character. Click a missing set piece to find it. |
| **Settlement** | Browse 88 base-game starts or open the installed 190 Expanded map to choose eligible settlements in Korea and the northwest. |

In **Portrait**, choose **Workshop** to browse an art pack alongside the selected campaign. Choose **TROM** or **190 Expanded** under **Identity → Campaign** to match Workshop artwork to that campaign’s characters. The same picker works for the founder and starting officers.

Hover over a tile for a larger preview, then click to select it. The picker shows complete illustrations and assembles layered faces with their campaign outfits. The larger preview uses your selected armour when its artwork has a matching layer. Duplicate illustrations share a tile, and you can search by their alternate names. When a complete Workshop illustration lacks a character record and its model cannot be identified, click the tile and choose the in-game male or female model.

Workshop packs can be found by filename or ID, or opened directly from disk. Complete image-only portraits can use their original artwork and unit card with a vanilla female 3D model. Exports that use Workshop artwork list the source pack as a dependency.

In the character catalogs, scroll through results while the search, filters, and page buttons stay in place. Lists show up to 40 entries per page. Trait, career, and portrait grids show up to 60.

Use **Text size** in the sidebar to choose 100%, 110%, 125%, or 150%. The change applies immediately across the editor and is remembered the next time you open Sect Forge.

Sect Forge checks for stable GitHub releases on startup. Click **Check for updates** beside the app version to check again. If an update is available, click **Update to v…** and let the download finish. Close the app on Windows or click **Quit to install** on macOS, then reopen Sect Forge. The macOS updater uses the Apple Silicon ZIP from the GitHub release. If an update check fails, **Open GitHub releases** takes you to the manual download.

## Screenshots

### Starting settlement

![190 CE map showing historical warlords and available settlements, with Danshui selected](docs/media/starting-settlement.jpg)

<details>
<summary><strong>Warlord playstyles, founder portraits, and equipment</strong></summary>

### Warlord playstyles

![Warlord playstyle picker showing culture filters and Kong Rong’s Trade Monopoly](docs/media/warlord-playstyles.jpg)

### Founder portraits

![Hovering over Diaochan shows her enlarged portrait while Cao Cao remains selected for the founder](docs/media/founder-portraits.jpg)

### Starting equipment

![Founder equipment showing Ancestral Pledge equipped, its Records stats, and the missing armour for the Fireborn set](docs/media/founder-equipment.jpg)

### Starting attributes

![Founder trait editor with Agile selected and the live Records attribute breakdown](docs/media/starting-attributes.jpg)

</details>

## Play a Sect, Cult, or Warlord

Choose **Warlord** under **Campaign rules** to browse 24 playstyles across the Han, Bandit, Yellow Turban, and Nanman families. The generated 190 CE campaign gives your founder a new faction with the selected warlord’s culture, recruitment permissions, reforms, building access, and faction rules. The historical warlord keeps their faction on the map. Warlord campaigns require the DLC that supplies the selected mechanics.

Warlord playstyles are experimental. Campaign starts have been checked through export in vanilla and TROM. Some faction-specific panels and scripted actions still need in-game verification.

| **Sect** | **Cult** |
| --- | --- |
| Grow Influence through doctrines and chapters. Collect donations, fund congregations, and send war chests to your patron. | Expand the Bandit Network, unlock capped recruits, and take timed raid contracts. |
| **36 reforms** across community, defence, and patronage. | **36 additional reforms** across raiding, recruitment, and stronghold development. |
| **Victory** when your chosen patron claims an imperial throne. | **Victory** after using **Sack and Withdraw** in 30 distinct commandery cities. |

For a **Sect**, envoys reveal the seats of active factions at the start. In **Diplomacy → Trade and Marriage**, offer **Make Regular Payments** as the only term. After the warlord accepts, confirm the recipient in **Choose a Patron** on your next turn. To switch patrons, make a fresh offer to another warlord and confirm them. Existing payment agreements continue under their original terms. Your sect wins if your current patron becomes Emperor or Empress. Endow up to five chapters. Each grants 6 Influence immediately and 1 Influence every three turns. Influence grants background income, diplomacy with all factions, faction-wide character satisfaction, and prestige at 25, 75, 150, 225, and 300. Sect ranks end at Duke or Duchess.

For a **Cult**, each new sack earns 5 Influence. Lose 1 per turn and 5 when a fence's contract expires. At 10, 25, and 50 Influence, gain +5%, +10%, and +20% settlement looting income. Market Fences can offer a five-turn contract after your first sack. Your armies lose campaign movement while the contract is open.

Sects can upgrade a **Meeting Hall** for recurring Sect Influence and culture income. Cults can upgrade a **Fences' Den** for banditry income and supply stockpiles. In TROM, build a **Wayside Shrine** or **Hidden Stash** in the attachment slot of an owned minor settlement.

### Sect Mode

Sect Mode is on by default for Sect and Cult campaigns. You can hold every settlement in one commandery. Acquiring territory in another moves your base and leaves your old holdings as ruins. **Supply Contracts** or **Smuggler Contracts** unlock upgrades that bypass material requirements for a higher construction cost while keeping settlement and slot requirements.

Turn Sect Mode off for unrestricted expansion and normal building resource requirements. Both settings use reforms to unlock advanced buildings and recruits. In TROM, a Sect using Sect Mode can research alternate access to selected standard elite units while keeping their class and skill requirements. Warlord campaigns default to unrestricted expansion and use their own building requirements in either setting.

### TROM 5.2

Install both TROM Workshop parts and select **TROM** on **Identity**. Enable the generated `!sects_<name>_trom.pack` above both parts in your mod manager. Sect Forge checks TROM Part 1's 190 CE start positions and places the faction in its selected settlement in both campaign modes.

Enable one generated faction pack at a time. Other mods that replace the same campaign start or research screen can conflict. Close the game before overwriting an existing pack.

### 190 Expanded

Install both [190 Expanded’s Extra Regions](https://steamcommunity.com/sharedfiles/filedetails/?id=3240150507) and [190 Expanded Factions & Characters](https://steamcommunity.com/sharedfiles/filedetails/?id=2875547086), along with their Workshop requirements. Choose **190 Expanded** on **Identity**. The picker uses the installed map and offers eligible Han, unoccupied, and rebel-held settlements in Korea, the northwest, and the rest of the expanded campaign. The **Warlords** layer shows the installed campaign’s leaders in their faction colours, including the Korean kingdoms. Hover over a pin to identify its leader and faction. Hollow squares mark unavailable settlements, including other warlords’ cities. Only the coloured settlement dots and the results list can select a start.

![The 190 Expanded settlement picker with Pyongyang selected on the Korean Peninsula](docs/media/190-expanded-map.jpg)

Place the generated `!!!sects_<name>_190_expanded.pack` above **Extra Regions** and **Factions & Characters** in your 190 Expanded load order. Start a new 190 CE campaign. The game creates the founder's opening army so it can take on more retinues and merge with other armies. Regenerate older packs and start a new campaign to apply this fix. 190 Expanded and TROM are distinct campaign bases.

### Starting equipment compatibility

When your court needs extra copies of limited equipment, the export may include the selected campaign’s `campaigns/ceo_data.ccd` with the affected world limits adjusted. This lets your characters receive their assigned gear while preserving the original supply for historical factions. Activate the generated pack at higher priority than its campaign base and check for other mods that replace the same file.

## Build from source

Sect Forge is a native Windows app built with Rust and GPUI. Its embedded `rpfm_lib` writer works directly with your local Three Kingdoms installation and the bundled scenario and database definitions.

1. Install the stable Rust MSVC toolchain.
2. In Visual Studio Build Tools, select **Desktop development with C++**, the **MSVC x64/x86 build tools**, and a **Windows 10 or 11 SDK**.
3. Open **x64 Native Tools Command Prompt for VS** and run the following from the repository directory.

```bat
cargo build --locked --release --bins
.\target\release\sect-forge.exe
```

If `link.exe` is missing, reopen the x64 developer prompt after installing the MSVC tools. For a missing `kernel32.lib`, check that the Windows SDK is installed and that `LIB` includes its `Lib\<version>\um\x64` directory. [Microsoft C++ command-line setup](https://learn.microsoft.com/en-us/cpp/build/building-on-the-command-line)

<details>
<summary><strong>Command-line exports</strong></summary>

```powershell
.\target\release\sect-forge-cli.exe build configs\jade_crane_society.json
```

Use `--game` to specify the installation and `--output` to choose an export folder. Run `traits` or `portraits --pack <file>` to look up trait and portrait keys.

| JSON field | Value |
| --- | --- |
| `variant` | `"sect"`, `"cult"`, or `"warlord"`. Defaults to `"sect"`. |
| `warlord` | Source faction key for `"warlord"`, such as `"3k_main_faction_kong_rong"`. |
| `sectMode` | `true` for the one-commandery rules. Defaults to `true`. |
| `tromCompat` | `true` to build against TROM 5.2. |
| `founderAge` | Starting age in years, from 18 to 80. Defaults to 18 when omitted. |
| `founderTitle` | Optional title shown on campaign selection and loading screens, up to 64 characters. Leaving it blank uses the faction name. |
| `legendaryFounder` | Marks the founder’s character template as unique and boosts the class’s default primary attribute by 80. Custom base values take precedence. The game’s Legendary badge requires a current attribute of at least 100. Defaults to `false`. |
| `founderAttributes` | Optional values from 5 to 200 keyed by `authority`, `expertise`, `resolve`, `instinct`, and `cunning`. Omitted attributes use the class defaults. |
| `startingCareer` | Optional career key, such as `3k_main_ceo_career_historical_zhao_yun`. |
| `skillTrees` | Optional `romance` and `records` entries for either a founder or a custom officer. Each entry contains a `preset` skill set key and optional `replacements` mapping original node keys to new skill keys. |
| `officers` | Up to 99 officer objects with `surname`, `forename`, `subtype`, `female`, and optional `age` (18–80). Character options include `artSet`, `portraitPack`, `legendary`, `attributes`, `startingCareer`, `startingTraits`, `startingAncillaries`. |
| `historicalOfficers` | Historical character template keys selected in **Recruit historical**. These share the 99 starting places with custom officers. |
| `adultHistoricalRecruits` | Start selected underage historical recruits at age 18 in a newly exported campaign. Defaults to off. |
| `relationships` | An array of links. For example, `{"first":"founder","tie":"oathsworn","second":{"officer":0}}` makes the founder and the first officer Oathsworn. Use `{"historical":"<character template key>"}` for a campaign character. Valid ties are `spouse`, `parent`, `friend`, `oathsworn`, `rival`, and `nemesis`. |
| `artSet`, `portraitPack` | Portrait key and optional source pack path. |
| `portraitModel` | Optional `male` or `female` model for a Workshop illustration without a campaign character record. |
| `subtype`, `startRegion` | Class and supported starting region keys, such as `3k_general_metal` and `3k_main_yizhou_island_capital`. |
| `startingTraits` | Array of trait keys, such as `3k_main_ceo_trait_personality_brave`. |
| `startingAncillaries` | Map of slot to item key. Save a project from the editor to get the keys for your selected equipment. |

The equipment map accepts `weapon`, `armour`, `mount`, `accessory`, and `follower`. Older projects can use `extra` for one accessory or follower. The Hepu scenario supplies campaign IDs and the base faction data.

</details>

## Versioning

The package version in [Cargo.toml](Cargo.toml#L3) drives the app footer and both executables’ `--version` output. Enable the Git hook once per clone with Git for Windows and PowerShell 7 on your PATH.

```powershell
git config --local core.hooksPath .githooks
```

The hook stages a **patch** bump on each commit by default and updates the app entry in `Cargo.lock`. For a compatible feature or a breaking change, choose a **minor** or **major** bump before committing. The hook uses the version you already staged. [Semantic Versioning](https://semver.org/) · [Git hooks](https://git-scm.com/docs/githooks)

```powershell
pwsh -File tools/version.ps1 minor  # Compatible feature
pwsh -File tools/version.ps1 major  # Breaking change
```

For a GitHub release, build both release binaries with `cargo build --release --locked --bins`. Run `pwsh -File tools/update-manifest.ps1` and upload the generated `sect-forge-update.json` alongside `sect-forge.exe`.

### Experimental macOS build

In **Actions → Build macOS app**, choose **Run workflow**. Leave the source ref blank to build the selected branch, or enter a tag or commit SHA. Download **Sect-Forge-macOS-arm64** from the completed run and open the ZIP inside it to extract `Sect Forge.app`. This is an Apple Silicon test build with an ad hoc signature. Steam game discovery and in-game pack loading still need verification on a Mac.

<details>
<summary><strong>Source and credits</strong></summary>

- `src/desktop.rs` and `src/desktop/` implement the editor. `src/main.rs` implements the CLI.
- `src/export.rs`, `src/startpos.rs`, and `src/trom.rs` write the pack and its campaign starts.
- `src/doctrines.rs`, `src/unlocks.rs`, and `src/script/` implement campaign progression.
- The bundled database definitions are from [RPFM Schemas](https://github.com/Frodo45127/rpfm-schemas) under the [MIT license](src/data/rpfm-schemas.LICENSE).

</details>
