# Install and manage add-ons

Open **Settings > Add-ons** to find, install and enable an add-on. The list
shows one row per add-on, with its current status, version and next action.
Use **Search add-ons** to find a name, description or ID. Filter by **Status**
or **Source** to narrow the results.

## Install from a repository

A new profile includes the official repository. Leave **Unknown sources** off
for official packages. For a local checkout or a repository ZIP, first
[add the repository](#maintain-a-local-repository).

1. Find the add-on in the list. If several repositories offer it, choose the
   intended **Source**. Select **Install** in its row.
2. In the side panel, check the source, trust level, version and dependencies.
   Review the requested network hosts, media access, FFmpeg access, external
   commands and tool updates. Expand **Technical details** for capabilities.
3. Select **Install** in the panel to confirm. The package starts disabled.
4. If prompted, enter each required setting and select **Save**. If a
   dependency is missing, install and enable that add-on first.
5. Review the installed version's permissions and select **Enable**.
   ErsatzRS checks readiness before activating the add-on. The row should
   now show **Enabled**.

Choose **Later** after installation to leave the package disabled. To resume,
select **Configure** or **Enable** in its row. If a change takes the add-on
outside the current filter, **Just changed** shows its state and next action
above the list.

Select the ellipsis (**…**) in a row or **Details** in the panel to open
`/settings/addons/<add-on-id>`. Use **Configuration** for optional settings
and **Status** for diagnostics. **Check** tests readiness without enabling the
add-on.

Expand **Defaults** below the list to set the **Default remote stream
processor** or adjust **Item detail pacing**. The
[platform reference](../reference/addons.md) lists supported capabilities.
Do not put executable commands in media YAML.

## Update an add-on

1. Select **Check for updates** to refresh the official catalog. This leaves
   installed packages unchanged. For a local source, [refresh the
   repository](#maintain-a-local-repository) instead.
2. Set **Status** to **Update available**. Compare the installed and offered
   versions, then select **Update** in the row.
3. Review the source and permissions of the new version and select **Update**
   in the panel. If the offer has changed, select **Refresh and review again**
   and check the new details before confirming.

ErsatzRS refuses downgrades and validates the package before replacing it.
It re-enables a previously active add-on only if the readiness check passes
and the update requests no new permissions. Otherwise it stays disabled.
Resolve any reported problem and review the installed permissions before
selecting **Enable**. A previously disabled add-on stays disabled.

## Install a local package

Only allow local files and checkouts you trust. Add-ons run with the
ErsatzRS service account's access.

1. Open **Settings > Add-ons > Manage sources**.
2. Under **Install from file**, select **Enable** for **Unknown sources**
   and confirm the warning.
3. Choose an add-on ZIP and select **Review file**. Check the package,
   version, dependencies and permissions before selecting **Install**.
4. On the detail page, verify the **Sideloaded** badge and save any required
   settings under **Configuration**. Select **Enable**, review the installed
   permissions and confirm.

A sideloaded package has no repository update source. Install a newer local ZIP
to update it. To replace a repository-backed package with a local ZIP of the
same ID, uninstall the existing package first. Disabling **Unknown sources**
later blocks new unverified installs and refreshes but preserves existing
packages.

The [package reference](../reference/addon-packages.md) describes the layout
and limits.

## Maintain a local repository

Open **Settings > Add-ons > Manage sources** and enable **Unknown sources**
under **Install from file**. Choose the procedure for your source.

- **Repository ZIP**. Choose the complete ZIP and select **Review file**.
  Verify the repository ID and offer count, then select **Add repository**.
  Select **Browse add-ons** to see its offers in the list. Uploading a newer
  bundle replaces the source. Each package update still needs confirmation.
- **Git checkout**. Expand **Advanced: local Git repositories** to find the
  checkout folder on the server. Use Git to clone the repository as a direct
  child of that folder, then select **Rescan folder**. To refresh it later,
  pull the changes with Git and select **Rescan folder** again.

A failed scan preserves the last valid offers and adds a health warning.
Removing a checkout withdraws its offers and leaves installed packages in
place. The [repository reference](../reference/addon-repositories.md)
describes the required layout.

For an installation marked **Legacy catalog · unmanaged**, select the
intended **Source**, then open the ellipsis (**…**) in the row. Review the
offer and choose **Use this source** to link the installed add-on to that
repository. Adoption preserves settings and persistent data.

## Configure secrets by reference

Open **Configuration** from the ellipsis (**…**) in the add-on row.
ErsatzRS stores ordinary settings in the database. For a secret, choose
one of the following references and select **Save**.

- For **Environment variable**, enter an uppercase environment-variable name
  already available to the ErsatzRS service.
- For **Secret file**, enter an absolute path readable by the service account.

Raw secret values are not displayed, persisted, placed in process arguments,
or included in diagnostics. Configure the environment variable or mounted file
outside the admin UI. Clear an optional secret setting by saving it with no
reference. This also disables the add-on until it passes a fresh check and is
enabled again.

## Disable or uninstall

If the row shows **Manage**, select it and choose **Disable**. You can also
open the ellipsis (**…**) and choose **Disable** or **Uninstall** on the
detail page, then confirm. Disabling blocks new invocations. An existing
stream stops when its playback session ends.

Disabling is blocked while another enabled package requires the add-on.
You cannot uninstall an add-on while another installed package, a Remote
Stream or an add-on media list still references it. Uninstalling removes
executables and disposable cache but keeps the add-on's persistent data.

Use **Support > Health Checks** to find failed local-source scans, missing
checkouts, modified package content, incompatible manifests, locally sourced
enabled packages, legacy unmanaged installations, and installed packages
without a readiness result.
