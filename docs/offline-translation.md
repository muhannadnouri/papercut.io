# Offline translation

Papercut can save an English reading copy of a Spanish or French document from Paste Text, a TXT file, an HTML article, or an EPUB on desktop and arm64 Android. On Android, keep Papercut open while it translates on the CPU. The original stays in your Library. Translation runs on your machine after you download the model.

## Choose a Linux download

Choose **Papercut** for the standard Vulkan build. It supports compatible Intel, AMD and NVIDIA GPUs. **Papercut-CUDA** offers CUDA translation on recent NVIDIA GPUs (Turing or newer) with a compatible driver. Both come as a Debian package, RPM and AppImage. Pick the format you normally use on Linux. On CachyOS, the AppImage is the simplest way to try both.

Both builds use the same Library and downloaded Hy-MT3 model. Install one package flavor at a time, or keep both AppImages and close one before launching the other. Either can use CPU translation. Integrated graphics share system memory, so try a short passage before starting a book. If a detected GPU runs out of memory loading the model, turn off hardware acceleration in **Translation Setup → Advanced** and start the job again. See [how to verify GPU offload and compare builds](offline-translation-maintenance.md#compare-cuda-and-vulkan-on-nvidia-linux).

## Translate a document

1. Open **Settings → Manage Models** and install **Hy-MT3 7B** (5.15 GB) or **Hy-MT3 1.8B** (1.35 GB). The smaller model translated faster on the tested Pixel CPU and can change important details such as times. You can close the manager while a model downloads. Open **Translate → Translation Setup** to choose which installed model to use for new translations. You can also reach the manager from Setup.
2. Open the original in your Library and choose **Translate Document**. Papercut selects Spanish or French when the document declares a supported language. Check the source language before starting, especially if the document has no language metadata. You can change it for this document. The Translation Setup button shows your selected model. The job summary shows the selected device and number of passages processed at once. In **Translation Setup → Advanced**, you can choose CPU or allow hardware acceleration. One passage at a time is the default. Supported Linux integrated GPUs can process two when there is enough memory.
3. Start translation. **View Live Draft** shows completed passages in reading order. The reader follows incoming passages while you are at the bottom. Scroll up to read at your own pace. Use the down arrow to return to the latest passage. The Translation tab shows a spinner while the job runs. You can close this view and return later. Cancelling before the final save discards the unfinished job.
4. Open the saved English copy in **Translated Documents** or the Library. If you are still in the live reader when the job finishes, Papercut opens the saved draft at your reading position. Removing the downloaded model later frees space and leaves saved copies readable.

## Read and compare

The note at the start of the draft lists the model, its quantization when known, and saved passage counts when available. The passage count tells you how much was translated. An English sentence can still change a name, number, or who did what. For example, one test article translated “have requested” as “have ordered” even though every passage appeared in English.

| What you see | What happened |
| --- | --- |
| English with the original emphasis | The draft passed the checks for that passage. |
| **Simplified Formatting** | You accepted a plain-text retry that dropped emphasis. Choose **View Original** to see which words were emphasized. |
| **Formatting Needs Review** | Papercut recovered the English by relaxing bold or italic placement. Compare the original to see which words the author emphasized. |
| A passage labeled as kept in Spanish or French | Papercut could not safely accept an English version. The source text and its formatting are available in place. |

Select text or click a paragraph and choose **View Original** to compare it. **Return to English Draft** takes you back to where you left. If Papercut cannot match the passage, it opens the source at the beginning. External links keep their imported destinations and show the usual confirmation before opening. Footnotes jump within the reader.

Papercut runs one translation job at a time. Once the current job finishes stopping or saving, you can start another document, retry retained passages, or resume an interrupted job.

New jobs automatically try eligible passages again before saving. Older drafts can offer **Retry** with an eligible passage count when there is a recovery method they have yet to use. With Hy-MT3 7B Q4_K_M, Retry can try a passage whose only available split needs one group of 191–200 words. The group must fit the model’s token budget. Retry can also offer an English passage when the model kept the final footnote number but damaged its link markup. For a single verified footnote inside a paragraph, Retry offers one intact translation with the note visible in both versions. Check that the number follows the same claim before accepting. For a paragraph of up to 190 words with multiple verified footnotes and an emphasized name, Retry can offer the whole paragraph for comparison. Check whose action or possession is described and which statement each footnote supports. For prose ending in one verified footnote, Retry can translate the words separately and put the original note back at the end. Compare the last claim before accepting. If emphasis was removed, the candidate and saved passage are labeled **Simplified Formatting**. Compare the candidate with the original and choose **Accept Translation** or **Keep Original** for each one. While your retry runs, the Translate tab shows **Retrying Original Passages**. After an interruption, choose **Resume Retry** to continue. Papercut saves the choices together when the retry finishes. Cancelling leaves the saved draft as it was. Automatic recovery keeps its 190-word limit. If no passage can be translated, the job reports failure. A partial draft shows how many passages remain in the source language.

If a saved draft kept a simple table cell in Spanish or French, **Retry** counts the whole cell once. When the translation succeeds, the cell shows the original followed by English. When the wording and formatting are identical, the reader and the exported draft show the reading once. The cell still counts as completed. Cells with line breaks, nested blocks or only a number stay as they were.

When a link points to the start or end of a paragraph, Papercut can keep that destination in place while translating the text. **Retry** also checks older drafts for these paragraphs. Links that point to a particular word or line inside a paragraph can still require keeping the original.

## Export or move a draft

Export the translation and original together to get a ZIP with the English HTML, its local images, and the exact imported HTML or EPUB. For pasted text and TXT imports, the ZIP includes a plain-text copy from the original reader. It preserves the readable paragraphs and line breaks, while the file encoding and spacing between paragraphs may differ. You can open the HTML outside Papercut. Older imports may require you to reimport the identical source file to recover its original bytes.

In a Library transfer, select both the source and its draft to take the original with you. Selecting just the draft carries its text, images and translation record. A receiving Library that has only the draft cannot supply the original for comparison or paired export. [Library transfer](library-transfer.md)

For implementation, release checks, and known quality limits, see the [translation maintainer guide](offline-translation-maintenance.md).
