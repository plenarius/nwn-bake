- **A screen of the app is files of its own.** Each screen's page file says its place in the bar, its stylesheets and its own
  engine methods, and the bar is made from them; each screen's module in `app/src/` holds its commands, which the build finds,
  and its state, with its permissions in a file of its own in `app/capabilities/`. Changelog entries wait in `changelog.d/`, a
  file each ([README](../README.md#development)). The app looks and works as before.
