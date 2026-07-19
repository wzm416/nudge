FROM python:3.12-slim
WORKDIR /app
RUN apt-get update && apt-get install -y curl && rm -rf /var/lib/apt/lists/*
COPY requirements.txt requirements-real.txt ./
ARG INSTALL_REAL=0
RUN if [ "$INSTALL_REAL" = "1" ]; then \
      pip install --no-cache-dir -r requirements-real.txt; \
    else \
      pip install --no-cache-dir -r requirements.txt; \
    fi
COPY app ./app
ENV CHATSOURCE_BIND=0.0.0.0:8090
ENV CHATSOURCE_SESSION_DIR=/data/session
EXPOSE 8090
VOLUME ["/data/session"]
CMD ["uvicorn", "app.main:app", "--host", "0.0.0.0", "--port", "8090"]
