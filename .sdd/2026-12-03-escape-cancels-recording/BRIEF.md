# 錄音中按 Escape 靜默取消（Escape Cancels Recording）— Requirements Brief

## Goal
當使用者透過任一快捷鍵觸發錄音（`Dictate`、`Dictate in English` 或 `Ask AI`）後，只要在錄音中按下 `Escape`，系統必須立即關閉並釋放麥克風、放棄該次錄音、不呼叫語音辨識（`Speech Provider`）或寫作助理（`Writing Assistant`）、不插入任何文字、不開啟 `Result Pop-up`、不寫入歷史紀錄（`History Entry`），並立刻靜默回到待機狀態（`Idle`），就像這次錄音從未發生過一樣。同時，錄音中按下的 `Escape` 必須被攔截，不可透傳給前景應用程式；而在非錄音狀態下，`Escape` 必須完全照常運作，不影響前景應用程式或 `Result Pop-up` 的關閉操作。

## Requirements
- 錄音中（`Listening`）按下 `Escape` 時，適用於所有三種 `Action`（`Dictate`、`Dictate in English`、`Ask AI`）：
  - 立即停止並釋放麥克風，丟棄已錄製的音訊。
  - 不呼叫 `Speech Provider`（不產生語音辨識請求），也不呼叫 `Writing Assistant`（不使用 AI）。
  - 不在前景應用程式插入任何文字，不開啟 `Result Pop-up`，且不新增 `History Entry`。
  - 底部浮動指示條立刻消失，選單列狀態回到待機（`Idle`），不顯示「Cancelled」停留提示。
  - 該次 `Escape` 按鍵（含按住時的重複觸發與放開）由本應用攔截，不透傳給前景應用程式。
- 取消後系統立即恢復待機（`Idle`），使用者可隨即再次觸發任一 `Action` 開始新的錄音。
- 非錄音狀態下（待機 `Idle`、處理中 `Working`、或 `Result Pop-up` / 設定 / 歷史紀錄視窗開啟但未錄音時），按下 `Escape` 不會被攔截，照常傳遞給前景應用程式或目前取得焦點的視窗（例如聚焦於 `Result Pop-up` 時按 `Escape` 仍可關閉視窗）。
- 錄音中若使用者同時按著修飾鍵與 `Escape`，仍會取消該次錄音並攔截 `Escape`，且放開修飾鍵時不會誤觸啟動下一次錄音。

## Examples (Specification by Example)
Each example lists **only** the data that affects the behavior — nothing more.

### Rule: 錄音中按下 Escape 立即關閉錄音、不呼叫 AI 且靜默回到待機
| # | Given (only relevant data) | When | Then |
|---|---|---|---|
| 1 (happy — Dictate) | 正在進行 `Dictate` 錄音，已錄製 3 秒語音 | 使用者按下 `Escape` | 麥克風立刻關閉且錄音被丟棄；不呼叫 `Speech Provider` 與 `Writing Assistant`；前景不插入文字；不新增 `History Entry`；浮動指示條立刻消失且狀態回到 `Idle` |
| 2 (happy — Dictate in English) | 正在進行 `Dictate in English` 錄音，已錄製 2 秒語音 | 使用者按下 `Escape` | 麥克風立刻關閉且錄音被丟棄；不呼叫 `Speech Provider` 與 `Writing Assistant`；前景不插入文字；不新增 `History Entry`；浮動指示條立刻消失且狀態回到 `Idle` |
| 3 (happy — Ask AI) | 正在進行 `Ask AI` 錄音（無論有無選取文字），已錄製 4 秒語音 | 使用者按下 `Escape` | 麥克風立刻關閉且錄音被丟棄；不呼叫 `Speech Provider` 與 `Writing Assistant`；不開啟 `Result Pop-up`；不新增 `History Entry`；浮動指示條立刻消失且狀態回到 `Idle` |
| 4 (boundary — 剛開始錄音) | 正在進行任一 `Action` 錄音，僅錄製 0.1 秒（短於 0.5 秒門檻） | 使用者按下 `Escape` | 麥克風立刻關閉且錄音被丟棄；不呼叫 `Speech Provider` 與 `Writing Assistant`；浮動指示條立刻消失且狀態回到 `Idle` |
| 5 (boundary — 取消後立即重試) | 剛在錄音中按下 `Escape` 回到 `Idle` | 使用者立即再次輕按 `Dictate` 快捷鍵 | 系統正常進入 `Listening` 並開啟麥克風開始新的錄音 |
| 6 (exception — 取消時同時按著修飾鍵) | 正在進行 `Dictate` 錄音，使用者按住右側 `Command` 鍵 | 使用者按下 `Escape` 後再放開右側 `Command` 鍵 | 錄音被取消、浮動指示條立刻消失且狀態回到 `Idle`；放開右側 `Command` 鍵不會重新啟動錄音 |

### Rule: 僅在錄音中攔截 Escape，非錄音狀態完全透傳
| # | Given (only relevant data) | When | Then |
|---|---|---|---|
| 1 (happy — 錄音中攔截) | 前景為編輯器或對話框，且本應用正在 `Listening` | 使用者按下並放開 `Escape` | 錄音取消且狀態回到 `Idle`；前景應用程式收不到任何 `Escape` 按下或放開事件 |
| 2 (boundary — 錄音中長按 Escape) | 前景為編輯器，且本應用正在 `Listening` | 使用者按住 `Escape` 觸發連續重複按鍵後再放開 | 錄音在第一次按下即取消；該次按住期間的重複事件與放開事件皆不透傳給前景應用程式；放開後下一次獨立按下 `Escape` 則正常傳給前景應用程式 |
| 3 (boundary — 待機時透傳) | 本應用處於 `Idle`（未錄音），前景開啟某個對話框 | 使用者按下 `Escape` | 本應用不做任何處理；`Escape` 完整傳遞給前景應用程式 |
| 4 (exception — 處理中透傳且不中止) | 使用者已結束錄音，本應用正處於 `Working`（轉文字或等待 AI 處理中） | 使用者按下 `Escape` | 目前的 `Working` 任務不受影響繼續完成；`Escape` 正常傳遞給前景應用程式 |
| 5 (exception — Result Pop-up 開啟且未錄音) | 本應用處於 `Idle`，`Result Pop-up` 開啟並取得焦點 | 使用者按下 `Escape` | `Escape` 不被全域攔截，由 `Result Pop-up` 接收並關閉視窗，焦點交還前景應用程式 |

## Out of Scope
- 在 `Working`（已結束錄音、正在語音轉文字或呼叫 AI 期間）按 `Escape` 中止進行中的網路請求。
- 自訂或變更取消錄音的快捷鍵（固定為 `Escape`）。
- 在錄音中的浮動指示條上新增額外文字提示或互動按鈕。

## Open Decisions
Items the PRD author should resolve:
- 無；所有行為邊界、攔截範圍與回饋方式均已確認。

## Context / Background
- 使用者原本希望新增「錄音中按 `Escape` 關閉錄音且不使用 AI，當作取消這次事件」的增強功能，並授權由代理人挑選最合適的細節方案。
- 實地檢視現有系統發現：錄音中按 `Escape` 取消麥克風與跳過 AI 的基礎路徑已存在，但存在兩個明顯落差：(1) `Escape` 未被攔截，會透傳誤關前景應用程式視窗或退出編輯狀態；(2) 取消後底部指示條仍會顯示「Cancelled」停留 2 秒，而非立刻靜默當作事件沒發生。本需求明確補齊這兩點並鎖定所有邊界情境。
- 開發工作流：`/clarify` → `/prd` → `/architecture` → `/implement`（code-first）→ `/improve-codebase` → `/contract` → `/review` → `/pr-prep`。
