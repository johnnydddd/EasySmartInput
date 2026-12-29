# EasySmartInput 專案指引

## 注意事項

- Use `agent-browser` for browser automation. Before the first use, run `agent-browser skills get core` and follow it.
- Avoid unnecessary secondary labels and descriptions. Let the layout do the explaining.
- 儘量減少使用 `useEffect`。
- 更改或開發完成後，自我檢視是否有 slop code，如果有就進行優化。
- 請以 UX 可用性專家的角度，運用雅各布定律（Jakob's Law）來設計系統。

## 小改版與本機安裝

每次完成一批會改變 EasySmartInput App 的小改版或修正，都要在交付前完成下列步驟。使用者若指定版本號或要求暫緩安裝，依當次指示處理。

1. 將 `version.json` 的修補版本號（patch）及組建號（build）各遞增一，並同步 `macos/Resources/Info.plist` 和 `README.md` 的目前版本資訊。
2. 執行與改動相關的測試，再執行 `./scripts/build-app.sh` 重新建置並驗證 App。
3. 執行 `./scripts/install-dev.sh`，將新版安裝到目前使用者的 `~/Library/Input Methods/EasySmartInput.app`。
4. 讀取已安裝 App 的 `Info.plist` 核對版本和組建號，並驗證簽章。在交付時回報已安裝的版本與任何未完成項目。
5. 若 EasySmartInput 已在執行，核對常駐程序載入的執行檔與安裝檔的裝置號及 inode。若仍使用舊檔，先記錄目前輸入來源，必要時暫切 ABC，正常結束舊程序並恢復原輸入來源。重新核對程序與輸入來源，若仍未載入新版，明確回報。

純文件或獨立測試調整若沒有改動 App，沿用目前的 App 版本。

## 推送 GitHub master 前

每次更新 GitHub 的 `master` 前，必須先更新 `README.md`，讓版本資訊、功能說明、使用方式與本次變更一致，並將 README 更新一併推送。若更新涉及下載連結，先確認該連結指向已發布的 Release 資產。
