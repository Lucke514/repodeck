//! Una cola que atienden pocos hilos, para leer muchas cosas sin frenar la ventana ni el equipo.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use eframe::egui::Context;

struct Queue<J> {
    jobs: VecDeque<J>,
    running: usize,
    /// Cambia al vaciar la cola: lo que pida un trabajo anterior ya no entra.
    epoch: u64,
}

/// Lo que hace un trabajo: una respuesta y, a veces, más trabajos.
type Work<J, A> = dyn Fn(J) -> (A, Vec<J>) + Send + Sync;

pub struct Pool<J, A> {
    queue: Arc<Mutex<Queue<J>>>,
    work: Arc<Work<J, A>>,
    threads: usize,
    sender: Sender<A>,
    answers: Receiver<A>,
}

impl<J: Send + 'static, A: Send + 'static> Pool<J, A> {
    pub fn new(threads: usize, work: impl Fn(J) -> (A, Vec<J>) + Send + Sync + 'static) -> Self {
        let (sender, answers) = channel();
        Self {
            queue: Arc::new(Mutex::new(Queue {
                jobs: VecDeque::new(),
                running: 0,
                epoch: 0,
            })),
            work: Arc::new(work),
            threads,
            sender,
            answers,
        }
    }

    pub fn push(&self, ctx: &Context, job: J) {
        let mut queue = lock(&self.queue);
        queue.jobs.push_back(job);
        self.hire(ctx, &mut queue);
    }

    /// Olvida lo que todavía no empieza. Lo que está en curso termina y responde igual.
    pub fn clear(&self) {
        let mut queue = lock(&self.queue);
        queue.jobs.clear();
        queue.epoch += 1;
    }

    pub fn answers(&self) -> impl Iterator<Item = A> {
        self.answers.try_iter()
    }

    fn hire(&self, ctx: &Context, queue: &mut Queue<J>) {
        if queue.running >= self.threads {
            return;
        }
        queue.running += 1;
        let worker = Worker {
            queue: self.queue.clone(),
            work: self.work.clone(),
            sender: self.sender.clone(),
            ctx: ctx.clone(),
            threads: self.threads,
        };
        thread::spawn(move || worker.run());
    }
}

struct Worker<J, A> {
    queue: Arc<Mutex<Queue<J>>>,
    work: Arc<Work<J, A>>,
    sender: Sender<A>,
    ctx: Context,
    threads: usize,
}

impl<J: Send + 'static, A: Send + 'static> Worker<J, A> {
    /// Trabaja hasta que no quede nada en la cola.
    fn run(self) {
        loop {
            let (job, epoch) = {
                let mut queue = lock(&self.queue);
                let Some(job) = queue.jobs.pop_front() else {
                    queue.running -= 1;
                    return;
                };
                (job, queue.epoch)
            };
            let (answer, more) = (self.work)(job);
            // Antes de responder: quien reciba la respuesta puede vaciar la cola.
            let mut queue = lock(&self.queue);
            if queue.epoch == epoch {
                queue.jobs.extend(more);
                while queue.running < self.threads && queue.running <= queue.jobs.len() {
                    queue.running += 1;
                    let helper = self.clone();
                    thread::spawn(move || helper.run());
                }
            }
            drop(queue);
            if self.sender.send(answer).is_err() {
                // La ventana se cerró: nadie espera el resto.
                let mut queue = lock(&self.queue);
                queue.jobs.clear();
                queue.running -= 1;
                return;
            }
            self.ctx.request_repaint();
        }
    }
}

impl<J, A> Clone for Worker<J, A> {
    fn clone(&self) -> Self {
        Self {
            queue: self.queue.clone(),
            work: self.work.clone(),
            sender: self.sender.clone(),
            ctx: self.ctx.clone(),
            threads: self.threads,
        }
    }
}

fn lock<J>(queue: &Mutex<Queue<J>>) -> MutexGuard<'_, Queue<J>> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::time::Duration;

    #[test]
    fn everything_is_done_with_no_more_than_the_agreed_threads() {
        let now = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let (inside, peak) = (now.clone(), most.clone());
        let pool = Pool::new(4, move |job: usize| {
            peak.fetch_max(inside.fetch_add(1, SeqCst) + 1, SeqCst);
            thread::sleep(Duration::from_millis(2));
            inside.fetch_sub(1, SeqCst);
            // Los primeros piden diez más cada uno.
            let more = if job < 5 {
                (0..10).map(|n| 100 + job * 10 + n).collect()
            } else {
                Vec::new()
            };
            (job, more)
        });
        for job in 0..5 {
            pool.push(&Context::default(), job);
        }
        let mut done: Vec<_> = (0..55)
            .map(|_| {
                pool.answers
                    .recv_timeout(Duration::from_secs(20))
                    .expect("falta una respuesta")
            })
            .collect();
        done.sort_unstable();
        let expected: Vec<_> = (0..5).chain(100..150).collect();
        assert_eq!(done, expected);
        assert_eq!(most.load(SeqCst), 4);
    }

    #[test]
    fn clearing_drops_what_waits_and_what_the_running_ones_ask_for() {
        let (go, wait) = channel::<()>();
        let wait = Mutex::new(wait);
        let pool = Pool::new(1, move |job: u8| {
            if job == 0 {
                wait.lock().unwrap().recv().unwrap();
                return (job, vec![1, 2]);
            }
            (job, Vec::new())
        });
        let ctx = Context::default();
        pool.push(&ctx, 0);
        while !lock(&pool.queue).jobs.is_empty() {
            thread::yield_now();
        }
        pool.push(&ctx, 3);
        pool.clear();
        pool.push(&ctx, 4);
        go.send(()).unwrap();
        let next = || pool.answers.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!([next(), next()], [0, 4]);
        while lock(&pool.queue).running > 0 {
            thread::yield_now();
        }
        assert_eq!(pool.answers().count(), 0);
    }
}
