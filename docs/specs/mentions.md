# Mention people in comments and markups

**Why:** a comment on a shared drawing is often meant for one person, and today nothing shows who it is for.

**Status:** not started. It follows the seven features in this folder.

1. Typing `@` in a comment, a reply, a text box or a markup's note lists people to pick from, by mouse or keyboard. Typing narrows the list. An email address or a lone `@` stays ordinary text.
2. The list holds the people who have commented in the open file and a team list. The team list can be edited in Preferences, saved to a file and loaded by others, as stamp sets are.
3. One comment can mention several people. Mentions stand out in the comment, the Comments panel and the drawing.
4. The mention is part of the comment's ordinary text, so other PDF programs show it. Who was mentioned is kept as well, and survives save, copy and paste, comment export and import, and merging markups.
5. The Comments panel can show only comments that mention me, or mention a chosen person, and how many are still open.
6. Opening a file with open comments that mention me says so, with a way to step through them.
7. "Me" is the name used on new comments. When no name is set, the app says so. Two people with the same name can be told apart in the list.
8. For colleagues only, the app can prepare a Teams message that names the file, the page and the comment. It opens in Teams as a draft, and the person presses Send themselves. The app sends nothing on its own.
9. A colleague is someone whose email address in the team list is at one of the company's own domains, which are set in Preferences and shared with the list. Anyone else can be mentioned, but no message is offered and the window says why. A commenter's name in a PDF alone never counts as a colleague.
10. The draft says that the PDF has to be shared separately. The message is shown before Teams opens, and only the names, file name, page and comment text go into it.
11. When Teams can't be opened, the app says so and lets the person copy the message.
12. Automation tools can add a mention, list the comments that mention someone, and return the prepared message without opening it.

## Notes

- Decided: Teams messages, for internal people only. No email.
- Teams opens a draft chat from a link (`https://teams.microsoft.com/l/chat/0/0?users=...&message=...`), so no sign-in or server is needed: <https://learn.microsoft.com/microsoftteams/platform/concepts/build-and-test/deep-link-teams#deep-link-to-start-a-new-chat>
- Real addresses and domains stay in the team list. They don't go in this repository, which is public.
