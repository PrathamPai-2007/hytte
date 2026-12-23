# 5. Shelf and file actions

The shelf is a place to park files and text while you switch windows.

## Using the shelf

- **Add:** drag files, folders or selected text to the top of the screen and drop them on the pill.
- **Take out:** open the Shelf pane and drag a tile into any app that accepts files.
- **Remove:** choose **Remove link** for a reference or **Delete shelf copy** for a file Hytte owns. **Undo** restores the removed tile. Hytte moves owned copies to `%APPDATA%\Hytte\shelf-recovery`, where you can retrieve them after the Undo card closes.

The shelf holds up to 12 items and keeps them after a restart. A tile points at your original file, so nothing is copied unless you set `mode = "copy"` ([Settings](07-settings.md#editing-configtoml)).

Choose **Pin** to keep an item at the front of the Shelf or keep a temporary screenshot. Choose **Collection** to assign an item to a named group. Clear the name to remove its membership. Use **Previous** or **Next** under the Shelf to switch views.

Choose **Copy to folder** on a file, or **Select items → Copy files to folder** for several. Hytte gives a copy a numbered name when the destination already has that filename and reports files it could not copy.

When you drag a supported image or a short text snippet, the pill offers actions while you hover over it. **Keep** shelves the original. **Read text**, **Copy as Markdown**, **To RGB**, **To date**, and JSON formatting copy their result when available. **Save note** files plain text in Notes. **QR code** puts a generated image on the Shelf, ready to drag out.

Drag a PNG, JPEG, WebP, or BMP directly from Edge or Chrome when the browser supplies the image data. Hytte keeps its own copy of images up to 16 MB. If a site only supplies a link or the image cannot be imported, save it in the browser first. Dropping works on the monitor the pill is on.

## Screenshots

With screenshot capture enabled, a Win+Shift+S screenshot lands on the shelf. The default retention is one minute. **Remove screenshots after** in Settings changes the timer or keeps screenshots on the shelf. A clock badge marks a
temporary screenshot. Select its tile to see the countdown and choose **Keep screenshot** to stop it. When a
screenshot expires, use **Undo** to put it back or find Hytte's copy in the recovery folder.

Select a screenshot or another supported image and choose **Preview** to inspect it in Shelf. The preview
shows the original dimensions and keeps the expiry countdown and **Keep screenshot** available. Choose
**Back** or press **Esc** in keyboard mode to return to the selected image's file actions.

Use **+** and **−** below the image to zoom, the arrow buttons to pan, and **Fit** to see the whole
image again. You can crop at any zoom level.

Choose **Redact**, draw a box and select **Apply redaction**. Use **Undo** to remove the last box,
or **Done** to return to the preview. **Copy** and **Save copy** permanently replace the marked
pixels with solid black in the output. The original stays in Shelf. Use **Read text** on an
unedited preview to extract text.

Choose **Float** to keep the preview above your other windows. Drag its title bar to move it.
Scroll to zoom, use the arrow keys to pan, and press **F** to fit or **Esc** to close.

Choose **Crop**, drag over the area to keep, then choose **Save copy**. Shelf saves a new PNG beside the
source. In keyboard mode, tab to the image and use the arrow keys to move the bottom-right corner, or
hold **Shift** to move the top-left corner. Shelf defers screenshot expiry while the crop is open.

## Files you copy

Turn on **Put files I copy with Ctrl+C on the shelf** in [Settings](07-settings.md) (`[shelf] shelve_copied = true`) and files you copy in Explorer land on the shelf, as links to the originals. Cutting (Ctrl+X) doesn't count, and neither does anything an app marks private. It's off by default.

## Clipboard history

**Keep a short clipboard history** (`[clipboard] history = true`, off by default) lists the last texts you copied under the shelf tiles; click one to copy it back. It keeps 20 clips of up to 4 KB in memory only (nothing is written to disk). Each clip is forgotten after 2 minutes (`[clipboard] expire_secs`; 0 keeps it until you lock the PC or it sleeps), and all of them go when you lock the PC, when it sleeps and when you switch the setting off. Hover a clip for **Copy** and **×** (delete just that one); **Clear** in the header forgets them all. `clear_when_emptied = true` also forgets them when the Windows clipboard is emptied (off by default, since apps empty it all the time). Text that looks like a password or token, anything a password manager copied (KeePass, KeePassXC, 1Password and Bitwarden are on the `ignore_apps` list) and anything an app marks as private are never kept. A plain password copied from a program that doesn't mark it private can't be told from ordinary text, so it is kept until it expires: copy those from a password manager. Windows has its own history too, on **Win+V**.

With [Ask](09-ask.md) on, hover a clip and click the **✦** to Explain, Summarise or Shorten it with a model on your PC.

## Batch exports

Choose **Select items** in the Shelf and click the tiles you want. Drag from any selected tile to take the group into another app. For selected images, pick **Combine PDF**, a longest-edge resize size, or a per-image compression limit. Hytte asks where to save the results. PDF pages follow Shelf order, and Hytte chooses unused output names. The result card shows the destination. After an export writes any files, choose **Open folder** to go there. Use **Details** to see each file's result or **Copy** to take the report with you.

## File actions

Use **Create ZIP** with selected files or folders. Hytte creates a new archive in the folder you choose. If selected items have the same name or a source is missing, the export reports the problem.

Use **Rotate 90°** on a supported image to save a new PNG beside the original.

Click a tile to see what you can do with it. Results are saved next to the original, and your original is never overwritten.

| File | Actions |
|---|---|
| PNG, JPG | **Compress**, **To PDF**, **Remove metadata**, **Read text**, **Copy as base64**, **Copy as Markdown** |
| WebP, BMP | The same, without **Remove metadata** |
| JSON, YAML | **Format** |
| Text snippet | **Copy text**, **QR code**, and a decode action if it fits (below) |
| Markdown | **Copy text** |
| Anything else | **Copy path** |

- **Compress** makes an image smaller than 5 MB.
- **To PDF** puts the image on an A4 page.
- **Remove metadata** strips camera and location data.
- **Read text** copies the text in an image. It needs a Windows language pack with OCR.
- **Format** tidies a file. On JSON, it switches between pretty and one line.
- **QR code** turns a snippet of up to about 2,300 characters into a QR image.
- **Copy as base64** works on images up to 2 MB.

### Decoding text

Drop a piece of text on the pill and select it. If it's one of these, Hytte offers to decode it and copies the result:

| Text | Action |
|---|---|
| A JWT | **Decode JWT**, which also says when it expires |
| A Unix timestamp | **To date** |
| Text with `%20`-style escapes | **URL decode** |
| Base64 | **Base64 decode** |
| A hex colour such as `#ff8800` | **To RGB** |

To save results in one folder, set `output_folder` ([Settings](07-settings.md#editing-configtoml)).

Next: [6. Everyday tools](06-everyday-tools.md)
