# Media source support

This page describes the end-user media-source workflows available in the
current beta.

| Source | Connection workflow | Library discovery | Item synchronization |
|---|---|---|---|
| Local folders | Complete in the admin UI | User creates each library | Complete for supported local media kinds |
| Jellyfin | Server address and API key | Checked before saving | Starts when selected libraries are saved |
| Plex | PIN sign-in discovers owned servers and optionally shared servers | Select **Refresh** on a server to load its libraries | Enable synchronization for selected libraries |
| Emby | Server address and API key | Checked before saving | Starts when selected libraries are saved |

## Emby and Jellyfin connections

Ask the server administrator for the direct server address and an API key
that can read `/System/Info` and `/Library/VirtualFolders`. Include the
server's base path if it uses one. Use the final URL because discovery
does not follow redirects. An invitation to a user account alone does
not supply this access. The Plex setting has no effect on these providers.

Open the provider under **Media Sources**, configure the connection and
select **Save**. ErsatzRS checks the server and retrieves the library list
before saving the address, server details, API key and libraries together.
A failed check leaves the previous configuration intact. Open **Libraries**
and enable synchronization for the movie and TV libraries you want.

## Shared Plex servers

1. Enable [shared server discovery](configuration.md#shared-plex-servers)
   only if you trust the servers shared with your Plex account.
2. Open **Plex** at `/media/sources/plex` and sign in. If already signed in,
   wait for the next account refresh.
3. On the shared server, select **Refresh**, then choose the libraries to sync.
   The server must be reachable from ErsatzRS.

If a share disappears, ErsatzRS retains the library and pauses scans.
Restoring the share and refreshing the account reuses the saved server
and library records.

## Supported media kinds

Local libraries can be created for Movies, TV Shows, Music Videos, Other
Videos, Songs, Images, and Remote Streams. Provider libraries expose the media
kind reported by the provider and allow synchronization to be enabled per
library.

## Path replacements

Plex, Jellyfin, and Emby source rows expose a **Paths** editor. A replacement
maps the provider's file-path prefix to the prefix visible to ErsatzRS. It does
not move or copy media.

Path replacements are needed only when the provider path cannot be read as-is,
for example when provider and ErsatzRS containers mount the same host folder at
different paths.

## Credentials

Provider tokens and API keys are persisted as secret-bearing configuration.
Do not put them in URLs, screenshots, issue reports, or exported examples.
