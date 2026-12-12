# Create your first faction

Build the **Keepers of the Orchid Ford**, a 190 CE sect led by Commander Han Ruilan. Give her an oathsworn Strategist, choose their coastal seat at Danshui, and export the faction for a new campaign.

You need a local installation of **Total War: THREE KINGDOMS** and the Sect Forge desktop editor. The example uses AW’s **RGG+RBG (MTU ONLY)** artwork for Han Ruilan and Wang Fangyue. You can follow the same steps with vanilla portraits. If you use Workshop artwork, install the source pack and follow the author’s campaign requirements. [Download Sect Forge](https://github.com/Borderliner/sect-forge/releases/latest) · [AW’s portrait pack](https://steamcommunity.com/sharedfiles/filedetails/?id=3611429622)

## 1. Name the faction and choose its rules

Open **Identity**. Wait for **Game connected** at the bottom of the sidebar. If the editor needs a game folder, point it to your *Total War THREE KINGDOMS* installation.

Choose **Vanilla → Sect** for this example. Under **Banner**, type **Keepers of the Orchid Ford** or click **Reroll** to browse names. Set the primary colour to `326151` and the secondary colour to `D2BA78` for the green and gold banner shown here. Keep **Sect Mode** on to play within one commandery. The empty founder’s seat is where you’ll add the character shown in the finished preview.

![Finished Identity page with the green and gold banner and Han Ruilan in the campaign preview](media/faction-identity.jpg)

For a matching gold emblem, open **Banner → Choose flag → Presets** and pick **Lotus Seal**. You can also search the installed flag collections or select **Import PNG**. Choose **Fit** to keep an entire image or **Fill** to crop it, then use the arrows and zoom controls to frame the emblem. Click **Use flag** to keep it in the project.

## 2. Seat a founder and choose her portrait

Click **Create founder** in the empty seat on **Identity** or **Roster**. On the character sheet, click the large illustration to open **Portrait**. Select **Workshop** and find the pack by filename or Workshop ID (`3611429622` for AW’s pack). **Open pack…** also lets you browse to a local `.pack` file.

Choose **Female** and select **Han Ruilan Earth**. Hovering over a tile previews the art. Clicking it selects it. If the editor asks for a campaign model, choose **Female** for Han Ruilan. Click **Done**, then **Save** when prompted.

![AW’s female portrait gallery with Han Ruilan selected and her full-length illustration visible](media/founder-portraits.jpg)

On the sheet, select **Commander**. Click **Edit** beside the name to enter family name **Han**, given name **Ruilan**, age **32**, and the title **Keeper of the Orchid Ford**. Set **Authority → Base** to **85**. With the gear and skills shown here, her starting Authority in **Romance** is **120**. Hover over the bar to see where the bonuses come from, or switch to **Records** to compare.

![Han Ruilan’s character sheet showing her Commander class, Authority base of 85 and starting gear](media/starting-attributes.jpg)

Click an equipment ring beside the illustration to inspect that slot. For this build, keep the default **Jian**. To try another weapon, leave **Can equip** selected, click **Equip** beside a weapon, then **Done**. Back on the character sheet, click **Choose founder** to seat Han Ruilan.

![Weapon picker comparing the Commander’s available weapons with the equipped Jian](media/founder-equipment.jpg)

## 3. Add a companion to the court

Open **Roster → Officer Library → Create officer**. Choose **Strategist** and select **Wang Fangyue Water** from the same AW pack. Under **Edit**, enter **Wang** as the family name, **Fangyue** as the given name, and **29** as her age. Set her **Cunning** base to **88**. Click **Done editing officer**, save when prompted, then click **Add to court** on her library card.

![Officer Library showing both AW portraits and the Add to court button on Wang Fangyue’s card](media/officer-library.jpg)

Return to **Court**. Han Ruilan has the gold **Founder** badge and Wang Fangyue appears under **Officers**. Roster cards open read-only. Choose **Edit** to make a change. When saving a roster edit, **Overwrite** updates the linked library character across projects. **Save as new officer** gives this roster its own copy.

![The court showing Han Ruilan as founder and Wang Fangyue as a starting Strategist](media/court-roster.jpg)

## 4. Make the pair oathsworn

Open **Relationships**, choose **Oathsworn**, then select **Han Ruilan** as the first character and **Wang Fangyue** as the second. Click **Add relationship**. Check **Starting relationships** for the line “Han Ruilan is oathsworn to Wang Fangyue.” The bond takes effect on turn one of a new campaign.

![The Oathsworn option and the saved starting relationship between the two officers](media/starting-relationships.jpg)

## 5. Choose Danshui

Open **Starting settlement** and search for **Danshui**, or click its dot on the island off the southeast coast. Check that the **Selected settlement** panel reads **Danshui** and **Unoccupied · City**. The **Warlords** toggle controls the leader portraits on the map. Use the wheel or the **+** and **−** buttons to zoom.

![Vanilla settlement picker with Danshui selected on the island off the southeast coast](media/starting-settlement.jpg)

## 6. Export and start the campaign

Choose **Save project…** to keep an editable JSON copy. Open **Review & export** and check the campaign base, founder, settlement and portrait dependency. Use **Change…** to choose an output folder if needed. Click **Export mod pack**. When the export finishes, **Show exported pack** opens its location.

![Export review for the Keepers of the Orchid Ford showing Danshui, the pack filename and the AW dependency](media/review-export.jpg)

Load `sects_keepers_of_the_orchid_ford.pack` in your mod manager. If your manager reads local mods from the game’s `data` folder, copy the exported pack there. Enable its listed portrait dependency and any requirements for the campaign base you chose. Enable one generated faction pack at a time.

These are the small campaign portraits written into the example’s exported pack. You can recognize Han Ruilan by her red flute and Wang Fangyue by her blue robes.

| Han Ruilan · Commander | Wang Fangyue · Strategist |
| --- | --- |
| ![Han Ruilan’s exported campaign portrait](media/export-han-ruilan.png) | ![Wang Fangyue’s exported campaign portrait](media/export-wang-fangyue.png) |

Start a **new 190 CE campaign**, choose your custom faction on the faction-selection screen, and enter Romance or Records mode. On turn one, look for **Han Ruilan** and **Wang Fangyue** in court and **Danshui** as your seat. For the sect victory, your next task is to secure a patron through diplomacy. [Campaign rules and victory conditions](../README.md#play-a-sect-cult-or-warlord)

## Try a different campaign

- **190 Expanded → Tribe** adds Di, Wuhuan, two Xianbei hosts and Xiongnu. Pick a tribe to see its units and horde building. Under **Banner**, use **Reset** to follow the tribe’s flag when switching between hosts.

- **Warlord** on **Identity** opens the playstyle picker. Pick a family and a historical leader to see which mechanics your custom founder will inherit. [Warlord playstyles](media/warlord-playstyles.jpg)
- **190 Expanded** uses the settlements and owners from your installed Expanded packs. Select that campaign base before picking a starting city. [Expanded map](media/190-expanded-map.jpg) · [Installation and load order](../README.md#190-expanded)
