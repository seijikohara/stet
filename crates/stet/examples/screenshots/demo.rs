//! The invented manual of a scheduler named Tidewater.

use std::{fs, io, path::Path};

/// The folder of the manual below the home folder.
pub const FOLDER: &str = "Documents/tidewater";

const FILES: [(&str, &str); 8] = [
    ("docs/start.md", START),
    ("docs/install.md", INSTALL),
    ("docs/guide/schedules.md", SCHEDULES),
    ("docs/guide/notifications.md", NOTIFICATIONS),
    ("docs/reference/configuration.md", CONFIGURATION),
    ("docs/reference/troubleshooting.md", TROUBLESHOOTING),
    ("docs/ja/はじめに.md", JAPANESE_START),
    ("docs/ja/設定.md", JAPANESE_CONFIGURATION),
];

/// Writes the manual.
pub fn create(folder: &Path) -> io::Result<()> {
    for (name, text) in FILES {
        let path = folder.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)?;
    }
    let images = folder.join("docs/images");
    fs::create_dir_all(&images)?;
    diagram()
        .save(images.join("queue.png"))
        .map_err(io::Error::other)
}

/// Draws three bars, which stand for the jobs in the queue.
fn diagram() -> image::RgbImage {
    image::RgbImage::from_fn(640, 200, |x, y| {
        let lane = y / 40;
        let is_bar = lane % 2 == 1 && x > 40 + lane * 60 && x < 300 + lane * 80;
        image::Rgb(if is_bar {
            [70, 110, 150]
        } else {
            [238, 238, 236]
        })
    })
}

const START: &str = "\
# Start with Tidewater

Tidewater runs jobs at the times that you select. It writes the output of each job to a log, \
and it sends a message when a job fails.

## Create your first job

In order to create a job, simply add a file to the folder `jobs`:

```yaml
name: nightly-report
schedule: \"30 2 * * *\"
command: ./report --format csv
```

The file is read by the scheduler within ten seconds. Please run `tidewater list` to see the \
new job.

## Run a job now

A job does not have to wait for its schedule. Type its name after `tidewater run`, and the \
scheduler starts it at once, writes the output to the terminal, keeps a copy of the output in \
the log folder, and returns the exit code of the command to your shell.

> [!NOTE]
> A job that you start by hand has the same time limit as a scheduled job.

## Next steps

- [ ] Read about [schedules](guide/schedules.md) and time zones
- [ ] Set up [messages](guide/notifications.md) for failed jobs
- [x] Compare the [settings](reference/configuration.md#time-limits)

For more information, [click here](reference/troubleshooting.md).
";

const INSTALL: &str = "\
# Install Tidewater

Tidewater needs macOS 14 or Linux with systemd.

1. Download the archive from <https://example.com/tidewater>.
2. Move `tidewater` to a folder in your `PATH`.
3. Run `tidewater init` to create the folder `jobs`.

After the installation, [create your first job](start.md#create-your-first-job).

## Update

Run `tidewater update`. The scheduler finishes the current jobs before it starts again. See \
the [release notes](releases.md) for the changes.
";

const SCHEDULES: &str = "\
---
title: Schedules
---

# Schedules

A schedule has five fields. The scheduler compares them with the local time.

| Field | Values | Example |
| --- | :---: | --- |
| Minute | 0–59 | `30` |
| Hour | 0–23 | `2` |
| Day of the month | 1–31 | `*` |
| Month | 1–12 | `*` |
| Day of the week | 0–6 | `1-5` |

## Time zones

Set `time_zone` in the [configuration](../reference/configuration.md) to use another time \
zone.

![Three jobs in the queue](../images/queue.png)

Ana Silva maintains this page. Return to the [first steps](../start.md).
";

const NOTIFICATIONS: &str = "\
# Messages

Tidewater sends a message when a job fails twice in a row.

## Email

Add the address to `email.to`. Mina Sato and Leo Fischer receive the messages of this example:

```toml
[email]
to = [\"mina@example.com\", \"leo@example.com\"]
```

An e-mail contains the last 20 lines of the log. See [time limits](../reference/configuration.md#limits) \
for jobs that never end.
";

const CONFIGURATION: &str = "\
# Configuration

Tidewater reads `tidewater.toml` at the start.

## Time limits

The key `limit` stops a job after a number of seconds. The default is 3,600.

## Log folder

The key `logs` contains the path of the log folder.

Go back to the [start](../start.md).
";

const TROUBLESHOOTING: &str = "\
# Troubleshooting

## A job does not start

1. Run `tidewater list`. The job must be in the list.
2. Compare the [schedule](../guide/Schedules.md) with the local time.
3. Read the log in the folder of the [configuration](configuration.md#log-folder).

## A job runs twice

Two schedulers read the same folder. Stop one of them.
";

const JAPANESE_START: &str = "\
# はじめに

Tidewater は、指定した時刻にジョブを実行します。ジョブの出力はログに保存されます。

## 最初のジョブを作る

フォルダー `jobs` にファイルを追加することで、ジョブを作成することができます。スケジューラーは、\
10 秒以内にファイルを読み込みます。

設定の一覧は、[設定](設定.md)を見てください。詳細は[こちら](../reference/configuration.md)です。

## サーバーで動かす

サーバで動かす場合は、`tidewater init --system` を実行します。複数のサーバーで同じフォルダーを使うと、\
ジョブが 2 回実行されるかもしれません。
";

const JAPANESE_CONFIGURATION: &str = "\
# 設定

Tidewater は、起動時に `tidewater.toml` を読み込みます。

| キー | 説明 | 既定値 |
| --- | --- | ---: |
| `limit` | ジョブの制限時間（秒） | 3600 |
| `logs` | ログのフォルダー | `logs` |

[はじめに](はじめに.md)に戻る。
";
