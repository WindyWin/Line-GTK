# Group members and conversation settings

## Member browsing

- Add a Members button to the group chat header. Open directly to the roster with search focused. Show the member count in the header once the roster has loaded.
- Keep search and the Members and Pending tabs above the scrolling list. Sort people by name, use initials for visual recognition, and distinguish an empty tab from a search with no matches.
- Keep Mute, Pin, Hide, Shared media, and Albums in Conversation settings. Include a Members link there for users who reach the roster through settings.

## Member actions

- Activate a member row to open the profile over the roster. Closing the profile restores the previous search and scroll position.
- Show Message for members with an existing, visible direct chat. Otherwise show Mention when the group composer is available. Keep Mention in the row menu when Message takes the visible slot.
- Insert a real LINE mention at the draft cursor, keep existing text and mentions, and focus the composer. Leave sending to the user.
- Offer View profile and Copy name in the row menu. Mark the current user's row with You. Show pending invitations in their own tab.

## Invitations

- Open Invite friends as a separate page in the roster window. Keep search and the Send invitations button visible while eligible friends scroll.
- Keep selected friends across search changes and show the selection count on the send button. Keep the selection on request failure and provide a refresh for eligible friends. After success, return to the roster and refresh its counts.
- Use the existing sidecar requests and retain account, group, and window guards on asynchronous responses.

## Verification

- Extend the GTK fixture to exercise the header entry, searching and switching tabs, opening and returning from a profile, row actions, selection across searches, invitation failures, and stale responses.
- Check light and dark themes and a narrow window. Run Rust formatting, Clippy, and tests.
