use std::{env, path::Path, str::FromStr};

use futures_util::StreamExt;
use regex::Regex;
use reqwest::StatusCode;
use tokio::{
    fs::{self, File},
    io::AsyncWriteExt,
};

const UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_2 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) EdgiOS/121.0.2277.107 Version/17.0 Mobile/15E148 Safari/604.1";

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().collect();

    // let shared_msg = "3.02 UlC:/ M@j.cA 10/26 # 真雕探花指# 浅跳一下  https://v.douyin.com/f-xAPQ1h5hc/ 复制此链接，打开Dou音搜索，直接观看视频！";
    for shared_msg in args.iter().skip(1) {
        let re = Regex::new(r"https?://v\.douyin\.com/[a-zA-Z0-9\-_]+/").unwrap();
        let mut share_url = String::new();
        for cap in re.captures_iter(&shared_msg) {
            share_url = cap[0].to_string();
        }
        if share_url != String::from("") {
            let (video_id, video_url) = get_video_info(&share_url).await.unwrap();
            let savepath = format!("./video/{}.mp4", video_id);
            match download(&video_url, &savepath).await {
                Ok(_) => println!("成功下载：{}", &video_url),
                Err(e) => eprintln!("下载{}发生错误：{:?}", &video_url, e),
            };
        } else {
            eprintln!("无法解析出有效链接")
        }
    }
}

async fn get_video_info(share_url: &str) -> Result<(String, String), Error> {
    let client = reqwest::Client::new();
    let response = client
        .get(share_url)
        .header("User-Agent", UA)
        .send()
        .await
        .map_err(|_| Error::FailGetResponse)?;
    let video_url = response.url().to_string(); //获取原始url
    let video_url = url::Url::parse(&video_url).map_err(|_| Error::FailParseUrl)?;
    let path_segments = video_url
        .path_segments()
        .map(|c| c.collect::<Vec<_>>())
        .ok_or(Error::NotValidUrl)?;
    let video_id = path_segments[2]; //获取视频id

    let new_share_url = format!("https://www.iesdouyin.com/share/video/{video_id}"); //拼接链接

    let response = client
        .get(new_share_url)
        .header("User-Agent", UA)
        .send()
        .await
        .map_err(|_| Error::FailGetResponse)?;

    if response.status() != StatusCode::OK {
        return Err(Error::FailGetResponse);
    }
    let content = response.text().await.map_err(|_| Error::FailGetContext)?;

    let re =
        Regex::new(r"window\._ROUTER_DATA\s*=\s*(.*?)</script>").map_err(|_| Error::FailToRegex)?;

    let mut data = String::new();
    for cap in re.captures_iter(&content) {
        data = cap[0].to_string();
    }
    let data = data
        .replace("window._ROUTER_DATA = ", "")
        .replace("</script>", "");
    let json_data = serde_json::Value::from_str(&data).map_err(|_| Error::FailParseJson)?;
    let video_data_list =
        &json_data["loaderData"]["video_(id)/page"]["videoInfoRes"]["item_list"][0];
    let video_url = &video_data_list["video"]["play_addr"]["url_list"][0];

    let video_url_no_watermark = video_url
        .to_string()
        .trim_matches(|c| c == '\"')
        .replace("playwm", "play");
    // println!("{}", video_url_no_watermark);
    Ok((video_id.to_string(), video_url_no_watermark))
}

async fn download(url: &str, savepath: &str) -> Result<(), Error> {
    let client = reqwest::Client::new();
    let response = client
        .get(url)
        .header("User-Agent", UA)
        .send()
        .await
        .map_err(|_| Error::FailGetResponse)?;

    if response.status().is_success() {
        let path = Path::new(savepath);
        if let Some(parent) = path.parent() {
            // 创建所有需要的父目录
            fs::create_dir_all(parent)
                .await
                .map_err(|_| Error::FailCreateDir)?;
        }
        // 创建一个新文件用于保存下载的内容
        let mut file = File::create(savepath)
            .await
            .map_err(|_| Error::FailCreateFile)?;
        let mut stream = response.bytes_stream(); //接受流媒体
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| Error::FailToStream)?;
            file.write_all(&chunk)
                .await
                .map_err(|_| Error::FailWriteFile)?; //保存
        }

        Ok(())
    } else {
        return Err(Error::FailGetResponse);
    }
}
#[derive(Debug)]
enum Error {
    FailGetResponse,
    FailParseUrl,
    FailParseJson,
    NotValidUrl,
    FailGetContext,
    FailCreateFile,
    FailCreateDir,
    FailWriteFile,
    FailToStream,
    FailToRegex,
}
