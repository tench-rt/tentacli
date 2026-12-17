use async_trait::async_trait;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UdpSocket;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

#[async_trait]
pub trait TransportRead: Send + Sync {
    async fn read(&mut self, buffer: &mut [u8]) -> anyhow::Result<usize>;
}

#[async_trait]
pub trait TransportWrite: Send + Sync {
    async fn write(&mut self, buffer: &mut [u8]) -> anyhow::Result<usize>;
}

pub struct TcpRead(pub OwnedReadHalf);
#[async_trait]
impl TransportRead for TcpRead {
    async fn read(&mut self, buffer: &mut [u8]) -> anyhow::Result<usize> {
        self.0.read(buffer).await.map_err(Into::into)
    }
}

pub struct TcpWrite(pub OwnedWriteHalf);
#[async_trait]
impl TransportWrite for TcpWrite {
    async fn write(&mut self, buffer: &mut [u8]) -> anyhow::Result<usize> {
        self.0.write_all(buffer).await?;
        Ok(buffer.len())
    }
}

pub struct UdpRead(pub Arc<UdpSocket>);
#[async_trait]
impl TransportRead for UdpRead {
    async fn read(&mut self, buffer: &mut [u8]) -> anyhow::Result<usize> {
        self.0.recv(buffer).await.map_err(Into::into)
    }
}

pub struct UdpWrite(pub Arc<UdpSocket>);
#[async_trait]
impl TransportWrite for UdpWrite {
    async fn write(&mut self, buffer: &mut [u8]) -> anyhow::Result<usize> {
        let sent = self.0.send(buffer).await?;
        if sent != buffer.len() {
            return Err(std::io::Error::from(std::io::ErrorKind::WriteZero).into());
        }
        Ok(sent)
    }
}

#[allow(dead_code)]
pub enum Protocol {
    TCP,
    UDP,
}
