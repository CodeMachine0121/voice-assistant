# Product Requirements Document (PRD)

**Status:** Finalized
**Version:** v1.0
**Owner:** Project owner
**Stakeholders:** Engineering, QA, Design

---

## 1. Background & Goal (Why & Goal)

- **Problem Statement:** 使用者在透過快捷鍵啟動語音錄音（`Dictate`、`Dictate in English` 或 `Ask AI`）後，若改變心意想按下 `Escape` 取消，目前會遇到兩個不良體驗：(1) `Escape` 沒有被攔截，會同時傳遞給前景應用程式，導致正在撰寫的對話框被誤關、輸入法選字被中斷或編輯器跳出輸入狀態；(2) 取消後底部浮動指示條會顯示「Cancelled」停留 2 秒，而非立刻靜默回到待機，無法呈現「就當作這次事件沒有發生」的無干擾體驗。
- **Expected Outcome:**
  - 在任一 `Action` 錄音中（`Listening`）按下 `Escape`，麥克風立即關閉且錄音被丟棄，完全不呼叫 `Speech Provider` 與 `Writing Assistant`，不寫入前景文字、不開啟 `Result Pop-up`、不新增 `History Entry`。
  - 底部浮動指示條立刻消失，選單列狀態直接回到 `Idle`，不顯示停留提示。
  - 錄音中按下的 `Escape`（含按住時的重複觸發與放開）完全被攔截，前景應用程式零誤觸；非錄音狀態下 `Escape` 100% 透傳，完全不干擾其他應用程式或 `Result Pop-up` 的關閉操作。
- **Out of Scope:**
  - 在 `Working`（已結束錄音、正在轉文字或等待 AI 處理期間）按 `Escape` 中止已送出的處理流程。
  - 自訂或更改取消快捷鍵（固定為 `Escape`）。
  - 在錄音中的浮動指示條新增額外文字提示或互動按鈕。

---

## 2. User Personas

- **Primary Role(s):** Mac 語音輸入與口說 AI 任務使用者（在編輯器、瀏覽器、通訊軟體、終端機等各式前景應用程式中日常使用本工具）。
- **Usage Context:** 在 macOS 桌面上隨時按下快捷鍵啟動 `Dictate`、`Dictate in English` 或 `Ask AI`；當誤觸快捷鍵、突然被打斷或不想送出這段語音給 AI 時，直覺按下 `Escape` 取消，且不希望這次 `Escape` 影響目前正在操作的前景視窗。

---

## 3. User Stories & Acceptance Criteria

### US-01 — [priority: P0]
**As a** 使用者，**I want** 在任何錄音動作進行中按下 `Escape` 時，系統立刻關閉麥克風、放棄錄音、不使用語音辨識或 AI，並立刻靜默回到待機，**so that** 我可以無負擔地取消誤觸或反悔的錄音，完全不浪費 AI 額度也不留痕跡。

```gherkin
Scenario: Dictate 錄音中按 Escape 立即取消且靜默回到待機
  Given 本應用正在進行 Dictate 錄音，且已錄製 3 秒語音
  When 使用者按下 Escape
  Then 麥克風立即停止並釋放，已錄製的音訊被丟棄
  And 不呼叫 Speech Provider，也不呼叫 Writing Assistant
  And 前景應用程式不插入任何文字，也不新增 History Entry
  And 底部浮動指示條立即消失，選單列狀態直接回到 Idle，不顯示「Cancelled」停留提示

Scenario: Dictate in English 錄音中按 Escape 立即取消且靜默回到待機
  Given 本應用正在進行 Dictate in English 錄音，且已錄製 2 秒語音
  When 使用者按下 Escape
  Then 麥克風立即停止並釋放，已錄製的音訊被丟棄
  And 不呼叫 Speech Provider，也不呼叫 Writing Assistant
  And 前景應用程式不插入任何文字，也不新增 History Entry
  And 底部浮動指示條立即消失，選單列狀態直接回到 Idle，不顯示「Cancelled」停留提示

Scenario: Ask AI 錄音中按 Escape 立即取消且不開啟 Result Pop-up
  Given 本應用正在進行 Ask AI 錄音，且已錄製 4 秒語音
  When 使用者按下 Escape
  Then 麥克風立即停止並釋放，已錄製的音訊被丟棄
  And 不呼叫 Speech Provider，也不呼叫 Writing Assistant
  And Result Pop-up 保持關閉，且不新增 History Entry
  And 底部浮動指示條立即消失，選單列狀態直接回到 Idle，不顯示「Cancelled」停留提示

Scenario: 剛開始錄音未滿 0.5 秒時按 Escape 立即取消並回到待機
  Given 本應用正在進行 Dictate 錄音，且僅錄製 0.1 秒
  When 使用者按下 Escape
  Then 麥克風立即停止並釋放，已錄製的音訊被丟棄
  And 不呼叫 Speech Provider，也不呼叫 Writing Assistant
  And 底部浮動指示條立即消失，選單列狀態直接回到 Idle

Scenario: 按 Escape 取消錄音後可立即開始新的錄音
  Given 使用者剛在錄音中按下 Escape 取消並回到 Idle
  When 使用者立即再次輕按 Dictate 快捷鍵
  Then 本應用進入 Listening 狀態並開啟麥克風開始新的錄音
  And 底部浮動指示條顯示 Dictate 錄音畫面且計時從 0:00 開始

Scenario: 錄音中按住右側 Command 時按 Escape 仍取消錄音且不誤觸重啟
  Given 本應用正在進行 Dictate 錄音，且使用者按住右側 Command 鍵
  When 使用者按下 Escape 後再放開右側 Command 鍵
  Then 錄音立即被取消，底部浮動指示條立即消失且狀態回到 Idle
  And 放開右側 Command 鍵不會啟動新的錄音
```

### US-02 — [priority: P0]
**As a** 使用者，**I want** `Escape` 僅在錄音中由本應用攔截，而在未錄音時照常傳遞給前景應用程式或已聚焦的視窗，**so that** 取消錄音不會誤關前景視窗，且平時使用其他軟體或關閉 `Result Pop-up` 完全不受影響。

```gherkin
Scenario: 錄音中按下並放開 Escape 時被本應用攔截，不透傳給前景應用程式
  Given 前景應用程式開啟一個可由 Escape 關閉的視窗，且本應用正在 Listening
  When 使用者按下並放開 Escape
  Then 本應用立即取消錄音並靜默回到 Idle
  And 前景應用程式收不到該次 Escape 的按下或放開事件

Scenario: 錄音中長按 Escape 時，當次按壓的重複與放開事件皆不透傳，之後的新按壓恢復透傳
  Given 本應用正在 Listening
  When 使用者按住 Escape 產生多次重複按鍵事件後再放開
  Then 錄音在第一次按下即被取消並回到 Idle
  And 該次按住期間的重複事件與放開事件皆不傳遞給前景應用程式
  When 使用者放開後再次獨立按下 Escape
  Then 該次新的 Escape 正常傳遞給前景應用程式

Scenario: 待機狀態下按 Escape 完全透傳給前景應用程式
  Given 本應用處於 Idle（未錄音）
  When 使用者按下 Escape
  Then 本應用維持 Idle 不做任何動作
  And Escape 完整傳遞給前景應用程式

Scenario: 處理中（Working）按 Escape 不中止任務且透傳給前景應用程式
  Given 使用者已結束錄音，本應用正處於 Working 狀態處理語音或 AI 任務
  When 使用者按下 Escape
  Then 進行中的 Working 任務不受影響並照常完成
  And Escape 正常傳遞給前景應用程式

Scenario: Result Pop-up 開啟且未錄音時，聚焦狀態按 Escape 仍可關閉 Result Pop-up
  Given 本應用處於 Idle，且 Result Pop-up 開啟並取得焦點
  When 使用者按下 Escape
  Then Escape 不被全域攔截，Result Pop-up 立即關閉
  And 若無其他本應用視窗開啟，焦點交還給先前的前景應用程式
```

---

## 4. Business Flow & Logic

- **Flow Diagram:**

```mermaid
flowchart TD
    A[使用者按下 Escape] --> B{本應用是否正在 Listening?}
    B -- 否（Idle / Working） --> C[完全透傳給前景應用程式或聚焦視窗]
    B -- 是（Listening） --> D[攔截此 Escape 的按下、重複與放開]
    D --> E[立即停止並釋放麥克風、丟棄錄音]
    E --> F[不呼叫 Speech Provider 與 Writing Assistant]
    F --> G[不插入文字、不開 Result Pop-up、不寫入 History]
    G --> H[浮動指示條立即隱藏、選單列回到 Idle]
```

- **Core Business Rules:**
  - **無 AI 呼叫保證**：只要在 `Listening` 階段收到 `Escape`，錄音結果立即丟棄，絕不進入語音辨識（`Speech Provider`）或寫作助理（`Writing Assistant`）流程，亦不寫入 `History Entry`。
  - **靜默取消**：取消錄音後視同該次事件從未發生——浮動指示條立即消失，選單列回到 `Idle`，不顯示「Cancelled」停留 2 秒。
  - **條件式攔截**：`Escape` 只有在系統處於 `Listening` 狀態時才會被攔截（包含該次按壓的自動重複與放開）；一旦離開 `Listening`（進入 `Idle` 或 `Working`），後續新的 `Escape` 按壓立即恢復透傳。
  - **啟動失敗還原**：若觸發錄音但啟動前即失敗（例如缺少麥克風權限或選取文字超過 10,000 字），系統維持非錄音狀態，`Escape` 不會被攔截。
- **Edge Cases:**
  - **麥克風尚未完全開啟前按 Escape**：進入 `Listening` 後即使麥克風裝置仍在開啟中（例如藍牙耳機），按下 `Escape` 仍會被攔截並於啟動步驟結束後立刻取消，不會送出任何語音辨識或 AI 請求。
  - **長按 Escape 跨越狀態轉換**：在 `Listening` 瞬間按住 `Escape` 會立即切換回 `Idle`，該次尚未放開的 `Escape` 的後續重複與放開事件仍須繼續攔截，直到放開為止，避免前景應用程式只收到孤立的放開事件或誤觸重複鍵。
  - **修飾鍵搭配 Escape**：錄音中若同時按著右側 `Command`（或其他修飾鍵）再按 `Escape`，須先中斷修飾鍵輕按判定再取消錄音，確保放開修飾鍵時不會立刻重新觸發錄音。

---

## 5. UI/UX Design & Interaction

- **Prototype Link:** N/A（沿用現有底部浮動指示條與選單列外觀）
- **Key Interactions:**
  - 錄音中（`Listening`）：底部浮動指示條照常顯示動作標籤、聲波與計時。
  - 錄音中按下 `Escape`：底部浮動指示條**立即消失**，選單列圖示直接回到待機（`Idle`）狀態，不顯示「Cancelled」文字或停留動畫。
  - 若 `Result Pop-up` 原本處於關閉狀態，取消錄音後維持關閉；也不主動改變視窗焦點。

---

## 6. Non-Functional Requirements

- **Performance:** 鍵盤監聽判斷目前是否正在錄音必須接近零延遲、不可阻塞系統按鍵事件傳遞，避免造成打字卡頓或系統停用全域按鍵監聽。
- **Security:** 取消錄音後音訊資料直接丟棄，絕不透過網路傳送至任何外部語音服務或本地 AI 服務。
- **Compatibility:** macOS 13+，與現有全域快捷鍵監聽及所有前景應用程式相容。
- **Analytics / Tracking:** N/A（本機應用無遠端遙測）。

---

## 7. Dependencies & Risks

- **External Dependencies:** 無新增外部依賴；沿用 macOS 既有的輸入監控與麥克風權限。
- **Known Risks:** 若跨執行緒同步「是否正在錄音」狀態時延遲過久，可能導致剛開始錄音的極短瞬間 `Escape` 未被攔截，或剛取消完立刻再按 `Escape` 被誤攔截。狀態標記必須在進入與離開 `Listening` 的第一時間立即更新。

---

## 8. Appendix

- 相關規格文件：
  - `.sdd/2026-12-03-escape-cancels-recording/BRIEF.md`
  - `.sdd/2026-12-02-spoken-task-result-popup/PRD.md`
  - `.sdd/2026-11-22-three-dictation-modes/PRD.md`
  - `.sdd/UL-MAP.md`
