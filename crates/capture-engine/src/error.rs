use thiserror::Error;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("Aucun jeu actif détecté (capture bureau désactivée).")]
    NoActiveGame,
    #[error("La capture de la fenêtre du jeu est bloquée : {0}")]
    CaptureBlocked(String),
    #[error("Le buffer circulaire RAM est vide.")]
    EmptyBuffer,
    #[error("Erreur FFmpeg : {0}")]
    Ffmpeg(String),
    #[error("Erreur audio WASAPI : {0}")]
    Audio(String),
    #[error("Erreur système Windows : {0}")]
    Platform(String),
    #[error("Erreur I/O : {0}")]
    Io(#[from] std::io::Error),
}

pub type CaptureResult<T> = Result<T, CaptureError>;
