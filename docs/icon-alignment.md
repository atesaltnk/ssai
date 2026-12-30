# SSAI 0.9.3 icon measurements

Each cell gives **left = right / top = bottom** in physical pixels. For example, `7/9` means 7 px on the left and right, 9 px above and below. A rectangular drawing can be centered with different horizontal and vertical margins.

These measurements come from Windows GDI and GDI+ output at half stroke coverage. For an icon next to a button label, the horizontal margins enclose the pair and the vertical margins refer to the icon. Labels are checked separately; native text with an odd number of spare pixels can have a one-pixel difference. The measurements below are for the displayed faces and row slots, including the smaller painted faces inside the Send and Free plan targets.

Run `cargo test --locked native_centering -- --nocapture --test-threads=1` on Windows to print the measurements in left, right, top, bottom order. The tests measure normal, hover and pressed buttons and compare their pixel positions. The toolbar runs in one, two, three and six columns. Specific numbers can change with Windows font rendering.

## Branding and settings

The original 2000 × 2000 tile has `297/329` around the two arcs and 757 px on all four sides of the center dot. The lettering export keeps the original pixels and removes 19 transparent columns after the final I. The letter tops and bottoms align around the tile's horizontal axis.

| Placement | 100% | 125% | 150% | 175% | 200% |
| :-- | --: | --: | --: | --: | --: |
| Settings logo, arcs | 5/6 | 6/7 | 7/8 | 9/10 | 10/11 |
| Capture hint logo, arcs | 4/5 | 5/6 | 7/7 | 8/9 | 9/10 |
| Shortcut keyboard | 1/11 | 1/14 | 1/17 | 2/20 | 2/23 |
| Answer language globe | 1/9 | 1/11 | 1/13 | 1/15 | 2/18 |
| AI provider layers | 1/9 | 1/11 | 2/14 | 2/16 | 2/18 |
| API key | 1/9 | 1/12 | 1/14 | 2/16 | 2/19 |
| Saved key shield | 2/14 | 2/17 | 2/21 | 3/24 | 3/28 |
| Clear key | 13/13 | 16/16 | 19/19 | 22/22 | 26/26 |
| Get a free key | 11/13 | 10/16 | 14/19 | 16/22 | 19/25 |
| General information | 1/5 | 1/6 | 1/7 | 1/8 | 2/10 |
| General warning | 1/5 | 1/6 | 1/7 | 1/8 | 2/10 |
| Offline OCR | 2/6 | 2/7 | 2/8 | 3/10 | 3/11 |
| Groq Free plan check | 4/5 | 5/6 | 6/8 | 6/9 | 7/10 |
| Answer length | 2/11 | 2/14 | 3/17 | 3/20 | 4/23 |
| Translate to globe | 1/9 | 1/11 | 1/13 | 1/15 | 2/18 |
| Custom prompt pencil | 2/11 | 2/13 | 3/16 | 3/18 | 4/22 |
| Answers information | 1/11 | 1/13 | 1/16 | 1/19 | 2/22 |
| Answers warning | 1/11 | 1/13 | 1/16 | 1/19 | 2/22 |
| Answer language chevron | 16/16 | 19/19 | 22/23 | 26/26 | 30/30 |
| Translation chevron | 16/16 | 19/19 | 22/23 | 26/26 | 30/30 |
| Selected language check, both menus | 10/8 | 12/9 | 15/11 | 17/13 | 19/15 |
| Save & capture | 58/15 | 69/18 | 85/22 | 98/25 | 114/29 |
| Capture area | 66/15 | 78/18 | 96/22 | 111/25 | 129/29 |
| Save & close | 66/17 | 80/21 | 98/25 | 112/29 | 131/34 |
| Save & return | 63/17 | 74/21 | 93/25 | 107/29 | 125/34 |
| Save & send | 68/17 | 81/21 | 101/25 | 115/29 | 134/34 |
| Answer back arrow | 18/13 | 18/15 | 24/18 | 27/21 | 33/24 |
| Back | 27/13 | 32/15 | 38/18 | 44/21 | 51/24 |

## Selection toolbar and answer title

| Placement | 100% | 125% | 150% | 175% | 200% |
| :-- | --: | --: | --: | --: | --: |
| Toolbar: Solve | 27/15 | 33/19 | 41/23 | 46/26 | 55/30 |
| Toolbar: Explain | 23/15 | 26/18 | 33/22 | 37/25 | 44/29 |
| Toolbar: Brief info | 17/15 | 19/19 | 26/23 | 27/27 | 33/31 |
| Toolbar: Read text | 16/14 | 17/17 | 23/21 | 25/24 | 30/27 |
| Toolbar: Translate | 16/13 | 17/16 | 23/19 | 25/22 | 31/26 |
| Toolbar: Custom | 22/14 | 24/17 | 31/21 | 35/24 | 43/28 |
| Title: Solve | 7/9 | 8/11 | 10/13 | 11/15 | 13/17 |
| Title: Explain | 6/8 | 8/10 | 9/12 | 11/14 | 13/16 |
| Title: Brief info | 8/9 | 10/11 | 11/13 | 13/16 | 16/18 |
| Title: Read text | 7/7 | 9/9 | 11/11 | 13/13 | 15/15 |
| Title: Translate | 6/6 | 8/8 | 9/9 | 11/11 | 13/13 |
| Title: Custom | 7/7 | 9/9 | 11/11 | 13/13 | 15/15 |
| Progress ring, all 90 angles | 8/8 | 10/10 | 12/12 | 14/14 | 16/16 |
| Settings | 10/10 | 12/13 | 15/15 | 17/18 | 20/21 |
| Minimize | 16/17 | 19/22 | 24/26 | 27/30 | 32/35 |
| Maximize | 16/13 | 20/16 | 24/19 | 28/22 | 32/26 |
| Close | 16/13 | 20/16 | 24/19 | 27/22 | 32/26 |
| Minimize when maximized | 18/29 | 22/37 | 27/44 | 31/51 | 36/59 |
| Restore | 17/24 | 22/30 | 26/36 | 31/43 | 35/49 |
| Close when maximized | 18/25 | 22/31 | 27/37 | 31/43 | 36/50 |

## Answers and prompts

| Placement | 100% | 125% | 150% | 175% | 200% |
| :-- | --: | --: | --: | --: | --: |
| Provider cloud | 1/11 | 1/13 | 1/16 | 1/18 | 1/21 |
| On device shield | 2/9 | 2/11 | 2/13 | 3/16 | 3/18 |
| Send follow-up | 9/9 | 11/11 | 13/13 | 15/15 | 17/17 |
| Send follow-up, disabled | 9/9 | 11/11 | 13/13 | 15/15 | 17/17 |
| Retry | 17/11 | 20/13 | 25/15 | 30/18 | 35/21 |
| Stop | 21/12 | 25/15 | 31/18 | 36/21 | 42/24 |
| Copy answer | 14/10 | 14/12 | 18/15 | 21/18 | 26/20 |
| Copy answer, disabled | 14/10 | 14/12 | 18/15 | 21/18 | 26/20 |
| Copy text | 24/10 | 28/12 | 33/15 | 39/18 | 46/20 |
| Copied | 32/12 | 38/15 | 47/18 | 54/21 | 63/24 |
| Copy failed | 18/10 | 20/12 | 26/14 | 27/16 | 34/19 |
| Retry image | 12/11 | 13/13 | 17/15 | 20/18 | 24/21 |
| Send text only | 15/12 | 14/14 | 20/17 | 21/20 | 28/23 |
| Error message | 1/1 | 1/1 | 1/1 | 1/1 | 2/2 |
| Open privacy settings | 24/13 | 24/15 | 33/18 | 36/21 | 46/24 |
| Send prompt | 19/11 | 19/13 | 25/16 | 28/19 | 34/21 |

## Windows icons

The native resource test loads every size from the executable. It checks the artwork on light and dark backgrounds and measures the two arcs and the center dot against the dark tile. The 42 px resource serves the taskbar at 175% scaling.

| Size (px) | Arcs | Dot |
| --: | --: | --: |
| 16 | 1/1 | 6/6 |
| 20 | 2/2 | 7/7 |
| 24 | 2/2 | 9/9 |
| 28 | 2/3 | 10/10 |
| 30 | 3/3 | 11/11 |
| 32 | 3/3 | 11/11 |
| 36 | 3/4 | 13/13 |
| 40 | 4/5 | 15/15 |
| 42 | 4/5 | 15/15 |
| 44 | 5/6 | 16/16 |
| 48 | 6/7 | 18/18 |
| 56 | 8/9 | 21/21 |
| 60 | 9/10 | 23/23 |
| 64 | 9/11 | 24/24 |
| 72 | 11/12 | 27/27 |
| 80 | 12/13 | 30/30 |
| 96 | 14/16 | 36/36 |
| 128 | 19/21 | 48/48 |
| 256 | 38/42 | 97/97 |
