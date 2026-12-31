# Import a channel package

Use **Channels** to create an editable channel from a trusted
[v1 ZIP](../reference/channel-packages.md). Enable and configure the
providers that handle the programme URLs first. The package cannot
install an add-on or give it additional permissions.

1. Open **Settings > Add-ons > Manage sources**. Under **Install from file**,
   enable **Unknown sources** and confirm. This setting also permits unverified
   add-on sources. Only enable it for files you trust.
2. Open **Channels > Import channel package** and choose the ZIP file.
3. Select **Preview**. Check the ID, name, logo, graphics count and
   bundled item count or HTTPS host. Compare the SHA-256 digest with the
   publisher's copy if available.
4. Choose **Cancel** to discard the review or **Create and programme channel**
   to import. Confirmation authorizes retrieval of the external feed, if
   present, and calls to enabled providers. The server assigns a number.
   If the ID already belongs to a channel, check the replacement
   instructions below before continuing.
5. Select **Edit Channel** to inspect the result. While the channel is
   disabled, find it under **Show Disabled**. Turn off **Unknown sources**
   when you no longer need it.
6. Check **Support > Health** for programming or artwork issues. The
   channel and programme guide become active after successful publication,
   scan and playout construction. Missing or ambiguous sources are skipped.
   If no item can be played the channel stays disabled.

Reviews expire after 15 minutes or a server restart. The server keeps up
to four pending reviews and drops the oldest when you open a fifth.
If the review expires or confirmation fails, check **Show Disabled**
before submitting a new upload. Health links missing package artwork to
the affected channel.

## Find and retry a programme

Open **Channels > Manage packages** and select **Channel programming**
for the channel. You can also follow that link immediately after import
or from a programming warning in **Support > Health**.
Select **Refresh** to see how far the current operation has progressed.
The report shows the latest attempt, which may differ from the lineup
still on air after a failed update.

| Group | Meaning | Next action |
|---|---|---|
| Available | The provider confirmed the programme. | Check the package status to see whether publication has finished. |
| Unavailable | The provider says it cannot play the programme. | Check access to the programme or request a corrected source. |
| Unknown | The check is pending or the server could not confirm availability. | Follow the reason beside the programme. For a missing or ambiguous provider, check the enabled add-ons. |

After correcting a provider problem, select **Retry** beside the affected
programme. The server checks that source again and keeps the other
results. Refresh the report to see the outcome. A successful retry can
activate a previously empty channel.

If **Retry** is absent, wait for the pending operation or follow the
package-level recovery prompt. For example, a failed HTTPS download
requires a feed refresh. After a rejected replacement, select **Current
programming** to retry a missing programme from the accepted bundled
feed. **Latest attempt** shows the rejected input for diagnosis. To use
that replacement, correct it and review the ZIP again. A database that
already lost the earlier checkpoints before upgrade requires a new
reviewed ZIP. Never use a source URL as the programme ID.

## Update the programming

Open **Channels > Manage packages**. For an HTTPS feed, select **Refresh
feed now** for a single update. Select **Enable daily refresh** for the
first scheduled update in 24 hours. **Stop daily refresh** cancels future
updates. An update already in progress can finish.

For either feed type, preview a different ZIP with the same package ID
under **Import channel package**. Check the target channel and the new
feed, then select **Replace programming**. This authorizes provider calls
and any new HTTPS request. The channel name, number, logo, graphics and
local preferences stay in place. A successful replacement turns daily
refresh off, even if the package still uses HTTPS. Enable it again if you
want the server to check that feed automatically.

Check **Support > Health** if programming does not change. If another
operator or a scheduled update changed the package during review, reload
the list and review the current version. A failed download or an
unplayable replacement keeps the previous programming. Correct the feed
or provider configuration before retrying.

A corrected ZIP can recover an untouched channel whose first build
failed before activation. If you have reordered repeated clips locally,
restore the original playlist order before refreshing. When an older
playlist already contains repeated clips with different track choices,
the server may be unable to prove which choice belongs to each programme.
Automatic replacement then stops to protect those choices. Keep that
playlist or detach the package and review a new import separately.

## Stop using a package

Select **Detach package** in **Manage packages** and confirm. This ends
the link, including scheduled updates. The channel, playlist, graphics
and media remain available. To remove the channel itself, use the
separate delete action in **Channels**.
