use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// 高频事件批量消费 sink。
/// 适合日志、下载分块、游戏输出等不需要逐条触发订阅者的场景。
pub struct BatchSink<T> {
    tx: mpsc::Sender<T>,
}

impl<T: Send + 'static> BatchSink<T> {
    /// `capacity`：channel 缓冲上限；
    /// `max_batch`：单次回调最多处理多少条；
    /// `flush_interval`：即使未满批，也会在时间窗口内刷新；
    /// `handler`：批量处理回调。
    pub fn new<F>(
        capacity: usize,
        max_batch: usize,
        flush_interval: Duration,
        mut handler: F,
    ) -> (Self, JoinHandle<()>)
    where
        F: FnMut(Vec<T>) + Send + 'static,
    {
        let (tx, mut rx) = mpsc::channel::<T>(capacity.max(1));
        let max_batch = max_batch.max(1);

        let join = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(flush_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut batch: Vec<T> = Vec::with_capacity(max_batch);

            loop {
                tokio::select! {
                    maybe = rx.recv() => {
                        match maybe {
                            Some(item) => {
                                batch.push(item);
                                while batch.len() < max_batch {
                                    match rx.try_recv() {
                                        Ok(item) => batch.push(item),
                                        Err(_) => break,
                                    }
                                }
                                if !batch.is_empty() {
                                    let to_process = std::mem::replace(
                                        &mut batch,
                                        Vec::with_capacity(max_batch),
                                    );
                                    handler(to_process);
                                }
                            }
                            None => {
                                if !batch.is_empty() {
                                    handler(batch);
                                }
                                break;
                            }
                        }
                    }
                    _ = ticker.tick() => {
                        if !batch.is_empty() {
                            let to_process = std::mem::replace(
                                &mut batch,
                                Vec::with_capacity(max_batch),
                            );
                            handler(to_process);
                        }
                    }
                }
            }
        });

        (Self { tx }, join)
    }

    /// 同步非阻塞发送；队列满时返回错误，由调用方决定丢弃或降级。
    pub fn try_send(&self, item: T) -> Result<(), mpsc::error::TrySendError<T>> {
        self.tx.try_send(item)
    }

    /// 异步发送；会等待 channel 有空位。
    pub async fn send(&self, item: T) -> Result<(), mpsc::error::SendError<T>> {
        self.tx.send(item).await
    }
}