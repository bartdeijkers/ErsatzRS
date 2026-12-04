module.exports = {
  extends: ["@commitlint/config-conventional"],
  rules: {
    "scope-enum": [
      2,
      "always",
      [
        "domain",
        "core",
        "ffmpeg",
        "infra",
        "app",
        "web",
        "scanner",
        "docs",
        "ci",
        "deps",
        "release",
        "status",
        // Feature domains and workflow areas already used in repository history
        // (and in CONTRIBUTING.md examples). Keep in sync with CONTRIBUTING.md.
        "addons",
        "e2e",
        "hls",
        "jukebox",
        "next",
        "plans",
        "porting",
        "progress",
        "scheduling",
        "teletext",
        "upstream",
      ],
    ],
  },
};
