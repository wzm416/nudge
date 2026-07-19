FROM python:3.12-slim
WORKDIR /app
RUN apt-get update && apt-get install -y curl && rm -rf /var/lib/apt/lists/*
COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt
COPY app ./app
ENV CHATSOURCE_BIND=0.0.0.0:8090
ENV CHATSOURCE_SESSION_DIR=/data/session
EXPOSE 8090
VOLUME ["/data/session"]
CMD ["uvicorn", "app.main:app", "--host", "0.0.0.0", "--port", "8090"]
