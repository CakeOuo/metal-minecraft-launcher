use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// 单步的决策：
/// - Continue：把值传给下一步
/// - Stop：提前结束，保留当前值作为最终结果
pub enum StepControl<T> {
    Continue(T),
    Stop(T),
}

#[derive(Debug, Clone)]
pub struct StepError(pub String);

impl fmt::Display for StepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StepError {}

pub type StepResult<T> = Result<StepControl<T>, StepError>;

/// 瀑布流失败时携带出错的步骤索引。
#[derive(Debug, Clone)]
pub struct WaterfallFailure {
    pub step_index: usize,
    pub error: StepError,
}

impl fmt::Display for WaterfallFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "waterfall step {} failed: {}", self.step_index, self.error)
    }
}

impl std::error::Error for WaterfallFailure {}

pub type SyncStep<T> = dyn Fn(T) -> StepResult<T> + Send + Sync;

pub type AsyncStep<T> =
dyn Fn(T) -> Pin<Box<dyn Future<Output = StepResult<T>> + Send>> + Send + Sync;

/// 同步有序步骤链。
pub struct WaterfallPipeline<T> {
    steps: Vec<Arc<SyncStep<T>>>,
}

impl<T> WaterfallPipeline<T> {
    pub fn new() -> Self {
        Self { steps: Vec::new() }
    }

    pub fn add_step<F>(&mut self, step: F)
    where
        F: Fn(T) -> StepResult<T> + Send + Sync + 'static,
    {
        self.steps.push(Arc::new(step));
    }

    pub fn run(&self, input: T) -> Result<T, WaterfallFailure> {
        let mut current = input;
        for (step_index, step) in self.steps.iter().enumerate() {
            match step(current) {
                Ok(StepControl::Continue(next)) => current = next,
                Ok(StepControl::Stop(value)) => return Ok(value),
                Err(error) => return Err(WaterfallFailure { step_index, error }),
            }
        }
        Ok(current)
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

impl<T> Default for WaterfallPipeline<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// 异步有序步骤链。闭包可以直接写 `async move { ... }`，
/// add_step 会自动 Box::pin。
pub struct AsyncWaterfallPipeline<T> {
    steps: Vec<Arc<AsyncStep<T>>>,
}

impl<T: Send + 'static> AsyncWaterfallPipeline<T> {
    pub fn new() -> Self {
        Self { steps: Vec::new() }
    }

    pub fn add_step<F, Fut>(&mut self, step: F)
    where
        F: Fn(T) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = StepResult<T>> + Send + 'static,
    {
        let wrapped: Arc<AsyncStep<T>> = Arc::new(move |input| Box::pin(step(input)));
        self.steps.push(wrapped);
    }

    pub async fn run_async(&self, input: T) -> Result<T, WaterfallFailure> {
        let mut current = input;
        for (step_index, step) in self.steps.iter().enumerate() {
            match step(current).await {
                Ok(StepControl::Continue(next)) => current = next,
                Ok(StepControl::Stop(value)) => return Ok(value),
                Err(error) => return Err(WaterfallFailure { step_index, error }),
            }
        }
        Ok(current)
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

impl<T: Send + 'static> Default for AsyncWaterfallPipeline<T> {
    fn default() -> Self {
        Self::new()
    }
}