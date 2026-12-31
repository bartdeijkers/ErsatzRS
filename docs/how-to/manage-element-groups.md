# Share graphics and teletext across channels

Open **Element groups** in the main menu. Start with existing entries in
**Graphics Elements** or **Teletext Elements**. You can combine both types
in a group or use just one type.

## Create and link a group

1. Select **Add group**, enter a unique name and choose the elements.
   Each teletext page in the group needs its own library page number.
2. Select **Save group**. You can leave the group unlinked for later use.
3. Select **Link** in the group row and check the intended channels.
4. Select **Review changes**. Check the channel numbers as well as the
   names. If a number is occupied, choose the suggested free number or
   skip that new channel. If the same page already has a channel number,
   you can share it. These choices leave the library numbers unchanged.
5. Select **Apply**. If the catalog changed in another window, reload and
   review the current assignments again.

Graphics apply when the stream starts with video transcoding. Copied video
keeps its original picture. An individual assignment of the same graphic
keeps its own variables. A group graphic that needs an unavailable file
or programme variable can be omitted during playback.

For each channel under **Teletext awaiting publication**, select
**Go to publication**. Check the page set and publish it when ready.
Existing broadcasts continue with their current edition until then.
Enable teletext in the channel settings if output is off.

## Edit, unlink or delete

Select a group name to change its contents. Review the effects on linked
channels before applying. To unlink a channel, select **Link**, clear the
channel, review the effects and apply. Individual assignments and links
from other groups remain. Check the publication list again after unlinking.

To delete a group, first unlink all channels. Open the group and select
**Delete**, then confirm. The library elements remain available. Outstanding
teletext publications still appear in the list.

## Export a ZIP

Select **Export** in the row. Check the list of pages, graphics, images
and required fonts. Then select **Download ZIP**. An unlinked group can
also be exported.

The ZIP contains a versioned JSON manifest, original-number TTI pages and
supported graphics with static PNG images. Install any listed fonts on the
destination separately. Channel assignments and overrides stay on the
source server. Review your own page text and images before sharing them.

If export is blocked, check the group name, missing files and local-only
graphics. Scripts, motion files, remote images and external subtitle
templates cannot be included. Use a separate group for portable items
if you need to keep those graphics on the channel. If the contents change
during export, reopen the panel and check them again.
